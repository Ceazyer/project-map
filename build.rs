use std::{env, fs, path::PathBuf, process::Command};
// Generate the native icon at build time, including small taskbar sizes.
fn icon() -> Vec<u8> {
    let sizes = [16u32, 24, 32, 48, 64];
    let mut head = vec![0, 0, 1, 0, sizes.len() as u8, 0];
    let mut pixels = Vec::new();
    for size in sizes {
        let mask = (size + 31) / 32 * 4 * size;
        let len = 40 + size * size * 4 + mask;
        head.extend([size as u8, size as u8, 0, 0, 1, 0, 32, 0]);
        head.extend(len.to_le_bytes());
        head.extend((6 + 16 * sizes.len() as u32 + pixels.len() as u32).to_le_bytes());
        for v in [
            40,
            size,
            size * 2,
            0x00200001,
            0,
            size * size * 4,
            0,
            0,
            0,
            0,
        ] {
            pixels.extend(v.to_le_bytes());
        }
        for i in 0..size * size {
            let x = (i % size) * 16 / size;
            let y = ((size - 1 - i / size) * 16) / size;
            let color: u32 = if (2..6).contains(&x) && (6..10).contains(&y) {
                0xffe49f88
            } else if (10..14).contains(&x) && ((2..6).contains(&y) || (10..14).contains(&y)) {
                0xfff2eeec
            } else if (x == 7 && (4..=12).contains(&y))
                || (y == 8 && (6..=7).contains(&x))
                || ((y == 4 || y == 12) && (7..=10).contains(&x))
            {
                0xffb4b8bc
            } else if (x == 0 || x == 15) && (y == 0 || y == 15) {
                0
            } else {
                0xff292b31
            };
            pixels.extend(color.to_le_bytes());
        }
        pixels.resize(pixels.len() + mask as usize, 0);
    }
    head.extend(pixels);
    head
}
fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    fs::write(out.join("app.ico"), icon()).unwrap();
    fs::write(out.join("app.rc"), "101 ICON \"app.ico\"\n").unwrap();
    let (tool, params, resource) = if cfg!(target_env = "msvc") {
        ("rc.exe", vec!["/nologo", "/foapp.res", "app.rc"], "app.res")
    } else {
        (
            "windres.exe",
            vec!["-i", "app.rc", "-O", "coff", "-o", "app.o"],
            "app.o",
        )
    };
    match Command::new(tool).args(params).current_dir(&out).status() {
        Ok(status) if status.success() => println!(
            "cargo:rustc-link-arg-bin=ProjectMap={}",
            out.join(resource).display()
        ),
        _ => println!("cargo:warning=Cannot build optional icon resource with {tool}"),
    }
}
