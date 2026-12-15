fn main() {
    println!("cargo::rerun-if-changed=cpp/timbre_stretch.cpp");
    println!("cargo::rerun-if-changed=vendor");

    let mut b = cc::Build::new();
    b.cpp(true)
        .std("c++14")
        .file("cpp/timbre_stretch.cpp")
        .include("vendor")
        .warnings(false);
    if b.get_compiler().is_like_msvc() {
        b.flag("/EHsc");
    }
    b.compile("timbre_stretch");
}
