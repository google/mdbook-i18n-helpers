// Copyright 2023 Google LLC
//
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//      http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

use crate::gettext::{add_stripped_summary_translations, translate, translate_book};
use crate::xgettext::paths::UniquePathBuilder;
use anyhow::{anyhow, Context};
use mdbook_preprocessor::book::{Book, BookItem, Chapter};
use mdbook_preprocessor::{Preprocessor, PreprocessorContext};
use polib::catalog::Catalog;
use polib::po_file;
use std::collections::{hash_map::Entry, HashMap};
use std::fs::File;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

/// Check whether the book has a single catalogue to translate from.
///
/// The book should be translated if:
/// * `book.language` is defined in mdbook config
/// * Corresponding {language}.po defined
fn should_translate(ctx: &PreprocessorContext) -> bool {
    // Translation is a no-op when the target language is not set
    if ctx.config.book.language.is_none() {
        return false;
    }

    // Nothing to do if PO file is missing.
    get_catalog_path(ctx)
        .map(|path| path.try_exists().unwrap_or(false))
        .unwrap_or(false)
}

/// Compute the path to the single catalogue.
fn get_catalog_path(ctx: &PreprocessorContext) -> anyhow::Result<PathBuf> {
    let language = ctx
        .config
        .book
        .language
        .as_ref()
        .ok_or_else(|| anyhow!("Language is not provided"))?;

    Ok(get_po_dir(ctx)?.join(format!("{language}.po")))
}

fn get_po_dir(ctx: &PreprocessorContext) -> anyhow::Result<PathBuf> {
    let po_dir: String = ctx
        .config
        .get("preprocessor.gettext.po-dir")?
        .unwrap_or_else(|| "po".to_string());
    Ok(ctx.root.join(po_dir))
}

/// Load a catalogue if it exists. Missing files leave their text untranslated.
fn load_catalog(path: &Path) -> anyhow::Result<Option<Catalog>> {
    let file = match File::open(path) {
        Ok(file) => file,
        Err(err) if err.kind() == ErrorKind::NotFound => return Ok(None),
        Err(err) => return Err(err).with_context(|| format!("Could not open PO file {path:?}")),
    };
    let catalog = po_file::parse_from_reader(file)
        .with_context(|| format!("Could not parse {path:?} as PO file"))?;
    Ok(Some(catalog))
}

fn translate_split_chapter(
    chapter: &mut Chapter,
    paths: &mut UniquePathBuilder,
    summary: Option<&Catalog>,
    translate_body: &mut impl FnMut(PathBuf, &mut String) -> anyhow::Result<()>,
) -> anyhow::Result<()> {
    paths.push(&chapter.name);
    if chapter.path.is_some() {
        translate_body(paths.get(), &mut chapter.content)?;
    }
    if let Some(summary) = summary {
        chapter.name = translate(&chapter.name, summary)?;
    }
    for item in &mut chapter.sub_items {
        if let BookItem::Chapter(child) = item {
            translate_split_chapter(child, paths, summary, translate_body)?;
        }
    }
    paths.pop();
    Ok(())
}

fn translate_split_book(book: &mut Book, directory: &Path, depth: usize) -> anyhow::Result<()> {
    let (mut paths, summary_path) = UniquePathBuilder::for_book(depth);
    let load = |path: &Path| load_catalog(&directory.join(path).with_extension("po"));
    let mut summary = load(&summary_path)?;
    if let Some(summary) = &mut summary {
        add_stripped_summary_translations(summary);
    }

    let mut catalogs = HashMap::new();
    let mut translate_body = |path: PathBuf, content: &mut String| {
        let catalog = if path == summary_path {
            // At depth 1, chapters before the first named part share the summary catalogue.
            summary.as_ref()
        } else {
            // Chapters beyond the split depth share their ancestor's catalogue.
            let catalog = match catalogs.entry(path) {
                Entry::Occupied(entry) => entry.into_mut(),
                Entry::Vacant(entry) => {
                    let catalog = load(entry.key())?;
                    entry.insert(catalog)
                }
            };
            catalog.as_ref()
        };
        if let Some(catalog) = catalog {
            *content = translate(content, catalog)?;
        }
        Ok(())
    };

    // Enter parts and chapters using their original titles, as xgettext does.
    for item in &mut book.items {
        match item {
            BookItem::PartTitle(title) => {
                paths.start_part(title);
                if let Some(summary) = &summary {
                    *title = translate(title, summary)?;
                }
            }
            BookItem::Chapter(chapter) => {
                translate_split_chapter(
                    chapter,
                    &mut paths,
                    summary.as_ref(),
                    &mut translate_body,
                )?;
            }
            BookItem::Separator => {}
        }
    }
    Ok(())
}

/// Preprocessor for gettext
pub struct Gettext;

impl Preprocessor for Gettext {
    fn name(&self) -> &str {
        "gettext"
    }

    fn run(&self, ctx: &PreprocessorContext, mut book: Book) -> anyhow::Result<Book> {
        let Some(language) = &ctx.config.book.language else {
            return Ok(book);
        };
        let depth: usize = ctx.config.get("preprocessor.gettext.depth")?.unwrap_or(0);
        if depth > 0 {
            let directory = get_po_dir(ctx)?.join(language);
            translate_split_book(&mut book, &directory, depth)?;
        } else if should_translate(ctx) {
            if let Some(mut catalog) = load_catalog(&get_catalog_path(ctx)?)? {
                add_stripped_summary_translations(&mut catalog);
                translate_book(&catalog, &mut book)?;
            }
        }
        Ok(book)
    }

    fn supports_renderer(&self, renderer: &str) -> mdbook_preprocessor::errors::Result<bool> {
        Ok(renderer != "xgettext")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mdbook_preprocessor::config::Config;
    use pretty_assertions::assert_eq;
    use std::str::FromStr;

    const DANISH_PO: &str = r#"
msgid ""
msgstr ""
"Language: da\n"
"Content-Type: text/plain; charset=UTF-8\n"

msgid "Hello"
msgstr "Hej"

msgid "Welcome to the book."
msgstr "Velkommen til bogen."
"#;

    /// Create a context for a book rooted in a fresh temporary directory.
    fn create_context(book_toml: &str) -> (PreprocessorContext, tempfile::TempDir) {
        let tmpdir = tempfile::tempdir().unwrap();
        let config = Config::from_str(book_toml).unwrap();
        let ctx = PreprocessorContext::new(tmpdir.path().to_path_buf(), config, "html".into());
        (ctx, tmpdir)
    }

    fn write_po_file(ctx: &PreprocessorContext, relative_path: &str, contents: &str) {
        let path = ctx.root.join(relative_path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, contents).unwrap();
    }

    fn create_book(content: &str) -> Book {
        let mut book = Book::new();
        book.push_item(BookItem::Chapter(Chapter::new(
            "Hello",
            content.into(),
            PathBuf::from("hello.md"),
            Vec::new(),
        )));
        book
    }

    fn first_chapter(book: &Book) -> &Chapter {
        match book.items.first() {
            Some(BookItem::Chapter(chapter)) => chapter,
            item => panic!("expected a chapter, got {item:?}"),
        }
    }

    #[test]
    fn test_name() {
        assert_eq!(Gettext.name(), "gettext");
    }

    #[test]
    fn test_supports_renderer() {
        assert!(Gettext.supports_renderer("html").unwrap());
        assert!(Gettext.supports_renderer("markdown").unwrap());
        // The xgettext renderer extracts the untranslated text.
        assert!(!Gettext.supports_renderer("xgettext").unwrap());
    }

    #[test]
    fn test_get_catalog_path_default_po_dir() {
        let (ctx, tmpdir) = create_context("[book]\nlanguage = \"da\"");
        assert_eq!(
            get_catalog_path(&ctx).unwrap(),
            tmpdir.path().join("po").join("da.po")
        );
    }

    #[test]
    fn test_get_catalog_path_custom_po_dir() {
        let (ctx, tmpdir) = create_context(
            "[book]\nlanguage = \"da\"\n\n[preprocessor.gettext]\npo-dir = \"translations\"",
        );
        assert_eq!(
            get_catalog_path(&ctx).unwrap(),
            tmpdir.path().join("translations").join("da.po")
        );
    }

    #[test]
    fn test_get_catalog_path_without_language() {
        let (mut ctx, _tmpdir) = create_context("");
        // mdbook defaults the language to "en", so clear it explicitly.
        ctx.config.book.language = None;
        assert!(get_catalog_path(&ctx).is_err());
    }

    #[test]
    fn test_should_translate_without_language() {
        let (mut ctx, _tmpdir) = create_context("");
        ctx.config.book.language = None;
        // A PO file alone is not enough, the language must also be set.
        write_po_file(&ctx, "po/en.po", DANISH_PO);
        assert!(!should_translate(&ctx));
    }

    #[test]
    fn test_should_translate_without_po_file() {
        let (ctx, _tmpdir) = create_context("[book]\nlanguage = \"da\"");
        assert!(!should_translate(&ctx));
    }

    #[test]
    fn test_should_translate_with_po_file() {
        let (ctx, _tmpdir) = create_context("[book]\nlanguage = \"da\"");
        write_po_file(&ctx, "po/da.po", DANISH_PO);
        assert!(should_translate(&ctx));
    }

    #[test]
    fn test_run_translates_chapter_name_and_content() {
        let (ctx, _tmpdir) = create_context("[book]\nlanguage = \"da\"");
        write_po_file(&ctx, "po/da.po", DANISH_PO);
        let book = Gettext
            .run(&ctx, create_book("Welcome to the book."))
            .unwrap();
        let chapter = first_chapter(&book);
        assert_eq!(chapter.name, "Hej");
        assert_eq!(chapter.content, "Velkommen til bogen.");
    }

    #[test]
    fn test_run_translates_chapters_from_their_split_catalogues() {
        let (ctx, _tmpdir) = create_context(
            "[book]\n\
             language = \"da\"\n\
             [preprocessor.gettext]\n\
             po-dir = \"translations\"\n\
             depth = 2",
        );
        write_po_file(
            &ctx,
            "translations/da/summary/summary.po",
            r#"
msgid ""
msgstr ""
"Language: da\n"
"Content-Type: text/plain; charset=UTF-8\n"

msgid "Guide"
msgstr "Vejledning"

#: src/SUMMARY.md:3
msgid "**Hello!**"
msgstr "**Hej!**"
"#,
        );
        write_po_file(&ctx, "translations/da/guide/hello.po", DANISH_PO);
        write_po_file(
            &ctx,
            "translations/da/guide/hello-1.po",
            &DANISH_PO.replace("Velkommen til bogen.", "Velkommen tilbage."),
        );

        let mut first = Chapter::new("Hello!", "Welcome to the book.".into(), "first.md", vec![]);
        first
            .sub_items
            .push(Chapter::new("Child", "Welcome to the book.".into(), "child.md", vec![]).into());
        let book = Book::new_with_items(vec![
            BookItem::PartTitle("Guide".into()),
            first.into(),
            Chapter::new("Hello?", "Welcome to the book.".into(), "second.md", vec![]).into(),
            Chapter::new("Extra", "Untranslated.\n".into(), "extra.md", vec![]).into(),
        ]);
        let book = Gettext.run(&ctx, book).unwrap();
        assert_eq!(book.items[0], BookItem::PartTitle("Vejledning".into()));
        assert_eq!(
            book.chapters()
                .map(|chapter| (chapter.name.as_str(), chapter.content.as_str()))
                .collect::<Vec<_>>(),
            [
                ("Hej!", "Velkommen til bogen."),
                ("Child", "Velkommen til bogen."),
                ("Hello?", "Velkommen tilbage."),
                ("Extra", "Untranslated.\n"),
            ],
        );
    }

    #[test]
    fn test_run_uses_the_single_catalogue_at_default_and_zero_depth() {
        for config in ["", "[preprocessor.gettext]\ndepth = 0"] {
            let (ctx, _tmpdir) = create_context(&format!(
                "[book]\nlanguage = \"da\"\n[output.xgettext]\ndepth = 2\n{config}"
            ));
            write_po_file(&ctx, "po/da.po", DANISH_PO);
            write_po_file(
                &ctx,
                "po/da/summary/hello.po",
                &DANISH_PO.replace("Hej", "Hallo"),
            );
            let book = Gettext.run(&ctx, create_book("Hello")).unwrap();
            assert_eq!(first_chapter(&book).content, "Hej");
        }
    }

    #[test]
    fn test_run_translates_plain_and_formatted_uses_of_a_summary_title() {
        let (ctx, _tmpdir) = create_context("[book]\nlanguage = \"da\"");
        write_po_file(
            &ctx,
            "po/da.po",
            r#"msgid ""
msgstr ""
"Language: da\n"
"Content-Type: text/plain; charset=UTF-8\n"

#: src/SUMMARY.md:3
msgid "**Hello**"
msgstr "**Hej**"
"#,
        );

        let book = Gettext.run(&ctx, create_book("**Hello**")).unwrap();
        let chapter = first_chapter(&book);
        assert_eq!(chapter.name, "Hej");
        assert_eq!(chapter.content, "**Hej**");
    }

    #[test]
    fn test_run_with_custom_po_dir() {
        let (ctx, _tmpdir) = create_context(
            "[book]\nlanguage = \"da\"\n\n[preprocessor.gettext]\npo-dir = \"translations\"",
        );
        write_po_file(&ctx, "translations/da.po", DANISH_PO);
        let book = Gettext.run(&ctx, create_book("Hello")).unwrap();
        assert_eq!(first_chapter(&book).content, "Hej");
    }

    #[test]
    fn test_run_without_po_file_leaves_book_unchanged() {
        let (ctx, _tmpdir) = create_context("[book]\nlanguage = \"da\"");
        let book = Gettext.run(&ctx, create_book("Hello")).unwrap();
        assert_eq!(first_chapter(&book).content, "Hello");
    }

    #[test]
    fn test_run_with_invalid_po_file() {
        let (ctx, _tmpdir) = create_context("[book]\nlanguage = \"da\"");
        write_po_file(&ctx, "po/da.po", "msgid \"Hello\"\nmsgstr \"unterminated");
        assert!(Gettext.run(&ctx, create_book("Hello")).is_err());
    }
}
