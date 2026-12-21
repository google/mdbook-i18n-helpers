// Copyright 2026 Google LLC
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

use anyhow::Context;
use mdbook_driver::MDBook;
use mdbook_renderer::RenderContext;
use polib::po_file;
use std::{fs, io::Seek, path::Path, process::Command};

#[test]
fn xgettext_can_be_disabled_without_losing_its_settings() -> anyhow::Result<()> {
    let root = tempfile::tempdir()?;
    let src = root.path().join("src");
    fs::create_dir(&src)?;
    fs::write(
        root.path().join("book.toml"),
        "[output.xgettext]\noptional = true\ndisabled = true\ngranularity = 0",
    )?;
    fs::write(src.join("SUMMARY.md"), "# Summary\n\n- [Intro](intro.md)")?;
    fs::write(src.join("intro.md"), "Welcome to the guide.")?;

    let book = MDBook::load(root.path())?;
    let destination = root.path().join("po");
    let mut context = RenderContext::new(book.root, book.book, book.config, &destination);
    let run = |context: &RenderContext| -> anyhow::Result<()> {
        let mut input = tempfile::tempfile()?;
        serde_json::to_writer(&mut input, context)?;
        input.rewind()?;
        let status = Command::new(env!("CARGO_BIN_EXE_mdbook-xgettext"))
            .stdin(input)
            .status()?;
        assert!(status.success(), "mdbook-xgettext exited with {status}");
        Ok(())
    };

    run(&context)?;
    assert!(!destination.exists());

    context.config.set("output.xgettext.disabled", false)?;
    run(&context)?;
    let catalogue = po_file::parse(&destination.join("messages.pot"))?;
    let message = catalogue
        .find_message(None, "Welcome to the guide.", None)
        .context("missing chapter message")?;
    assert_eq!(Path::new(message.source()), Path::new("src/intro.md"));
    Ok(())
}

#[test]
fn xgettext_writes_separate_catalogues_for_the_summary_and_chapter() -> anyhow::Result<()> {
    let root = tempfile::tempdir()?;
    let src = root.path().join("src");
    fs::create_dir(&src)?;
    fs::write(
        root.path().join("book.toml"),
        "[output.xgettext]\ndepth = 2",
    )?;
    fs::write(
        src.join("SUMMARY.md"),
        "# Summary\n\n# Guide\n\n- [Introduction](intro.md)",
    )?;
    fs::write(src.join("intro.md"), "Welcome to the guide.")?;

    let book = MDBook::load(root.path())?;
    let destination = root.path().join("po");
    let context = RenderContext::new(book.root, book.book, book.config, &destination);
    let mut input = tempfile::tempfile()?;
    serde_json::to_writer(&mut input, &context)?;
    input.rewind()?;
    let status = Command::new(env!("CARGO_BIN_EXE_mdbook-xgettext"))
        .stdin(input)
        .status()?;
    assert!(status.success(), "mdbook-xgettext exited with {status}");

    let summary = po_file::parse(&destination.join("summary/summary.pot"))
        .context("reading the summary catalogue")?;
    assert!(summary.find_message(None, "Introduction", None).is_some());
    let chapter = po_file::parse(&destination.join("guide/introduction.pot"))
        .context("reading the chapter catalogue")?;
    assert!(chapter
        .find_message(None, "Welcome to the guide.", None)
        .is_some());
    Ok(())
}
