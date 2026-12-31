// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Hüseyin Kutsi Balcı and the Diskopolis contributors

fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    // Give the .exe its icon and file details.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        resource();
    }
}

fn resource() {
    let mut r = winresource::WindowsResource::new();
    r.set_icon("assets/icon.ico");
    r.set("ProductName", "Diskopolis");
    r.set("FileDescription", "Diskopolis");
    r.set("LegalCopyright", "© 2026 Hüseyin Kutsi Balcı, GPL-3.0-or-later");
    // A missing resource compiler only costs the icon.
    if let Err(e) = r.compile() {
        println!("cargo:warning=no icon in the exe: {e}");
    }
}
