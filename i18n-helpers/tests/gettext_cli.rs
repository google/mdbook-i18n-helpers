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

use mdbook_preprocessor::book::{Book, BookItem};
use mdbook_preprocessor::{PreprocessorContext, MDBOOK_VERSION};
use std::{io::Seek, process::Command};

#[test]
fn supports_reports_renderer_support_through_its_exit_status() {
    for (renderer, expected) in [("html", 0), ("xgettext", 1)] {
        let output = Command::new(env!("CARGO_BIN_EXE_mdbook-gettext"))
            .args(["supports", renderer])
            .output()
            .unwrap();
        assert_eq!(
            output.status.code(),
            Some(expected),
            "{renderer}: {output:?}"
        );
    }
}

#[test]
fn preprocess_warns_only_for_incompatible_mdbook_versions() -> anyhow::Result<()> {
    let root = tempfile::tempdir()?;
    let mut context =
        PreprocessorContext::new(root.path().to_owned(), Default::default(), "html".into());
    let mut book = Book::new();
    book.push_item(BookItem::PartTitle("Introduction".into()));

    for (version, expect_warning) in [(MDBOOK_VERSION, false), ("0.0.0", true)] {
        context.mdbook_version = version.into();
        let mut input = tempfile::tempfile()?;
        serde_json::to_writer(&mut input, &(&context, &book))?;
        input.rewind()?;
        let output = Command::new(env!("CARGO_BIN_EXE_mdbook-gettext"))
            .stdin(input)
            .output()?;

        assert!(output.status.success(), "{version}: {output:?}");
        assert_eq!(serde_json::from_slice::<Book>(&output.stdout)?, book);
        let stderr = String::from_utf8(output.stderr)?;
        assert_eq!(
            stderr.contains("built against mdbook version"),
            expect_warning,
            "{version}: {stderr}"
        );
    }
    Ok(())
}
