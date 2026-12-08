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

use std::process::Command;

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
