use std::{fs, path::PathBuf, process::Command};
fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    let dir = PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    let mut pix = vec![];
    for y in 0i32..64 {
        for x in 0i32..64 {
            let u = x + (y - 32) / 4;
            let black = (13..50).contains(&u)
                && (14..50).contains(&y)
                && (u < 22 || y < 22 || y >= 42 || (y >= 29 && (u >= 40 || u >= 29 && y < 36)));
            pix.extend(if black {
                [20, 21, 23, 255]
            } else {
                [255, 229, 43, 255]
            });
        }
    }
    fs::write(dir.join("icon.rgba"), &pix).unwrap();
    let mut ico = vec![0, 0, 1, 0, 1, 0, 64, 64, 0, 0, 1, 0, 32, 0];
    for v in [16936u32, 22, 40, 64, 128, 0x200001, 0, 16384, 0, 0, 0, 0] {
        ico.extend(v.to_le_bytes());
    }
    for row in pix.chunks(256).rev() {
        for p in row.chunks(4) {
            ico.extend([p[2], p[1], p[0], p[3]]);
        }
    }
    ico.extend([0; 512]);
    fs::write(dir.join("app.ico"), ico).unwrap();
    fs::write(dir.join("app.rc"), "1 ICON \"app.ico\"").unwrap();
    if Command::new("rc.exe")
        .current_dir(&dir)
        .args(["/nologo", "app.rc"])
        .status()
        .is_ok_and(|x| x.success())
    {
        println!("cargo:rustc-link-arg={}", dir.join("app.res").display());
    }
}
