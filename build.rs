// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
//! Icon and version information of the Windows executable.

fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        winresource::WindowsResource::new()
            .set_icon("assets/icon.ico")
            .set("ProductName", "AllPeripheral")
            .set("FileDescription", "AllPeripheral")
            .set("LegalCopyright", "Copyright (C) 2026 IvelianK. GPL-3.0-or-later")
            .compile()
            .expect("could not embed the Windows resources");
    }
}
