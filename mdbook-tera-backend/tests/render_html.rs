// Copyright 2026 Google LLC
//
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//      https://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

use std::{fs, process::Command};

#[test]
fn renders_a_template_include_in_a_nested_html_page() -> anyhow::Result<()> {
    let root = tempfile::tempdir()?;
    let templates = root.path().join("templates");
    fs::create_dir(&templates)?;
    fs::write(templates.join("note.html"), "<aside>Note</aside>")?;

    let chapter = root.path().join("book/html/guide");
    fs::create_dir_all(&chapter)?;
    let page = chapter.join("intro.html");
    fs::write(&page, r#"<main>{% include "note.html" %}</main>"#)?;

    let context = root.path().join("context.json");
    fs::write(
        &context,
        r#"{
            "version": "0.5.0",
            "root": ".",
            "book": { "items": [] },
            "config": { "output": { "html": {}, "tera-backend": { "template_dir": "templates" } } },
            "destination": "book/tera-backend"
        }"#,
    )?;
    let output = Command::new(env!("CARGO_BIN_EXE_mdbook-tera-backend"))
        .current_dir(root.path())
        .stdin(fs::File::open(context)?)
        .output()?;

    assert!(output.status.success(), "{output:?}");
    assert_eq!(
        fs::read_to_string(page)?,
        "<main><aside>Note</aside></main>"
    );
    Ok(())
}
