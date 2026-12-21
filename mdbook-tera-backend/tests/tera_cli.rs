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

use std::{fs, process::Command};

#[test]
fn reports_missing_html_backend() -> anyhow::Result<()> {
    let root = tempfile::tempdir()?;
    let input = root.path().join("context.json");
    fs::write(
        &input,
        r#"{
            "version": "0.5.0",
            "root": ".",
            "book": { "items": [] },
            "config": { "output": { "tera-backend": {} } },
            "destination": "book/tera-backend"
        }"#,
    )?;

    let output = Command::new(env!("CARGO_BIN_EXE_mdbook-tera-backend"))
        .current_dir(root.path())
        .stdin(fs::File::open(input)?)
        .output()?;
    assert!(!output.status.success(), "{output:?}");
    let stderr = String::from_utf8(output.stderr)?;
    assert!(
        stderr.contains("Could not find the HTML backend"),
        "{stderr}"
    );
    Ok(())
}
