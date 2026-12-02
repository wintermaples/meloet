//! Not supported yet: the process ends the ordinary way.

#[cfg(any(test, feature = "dev-hooks"))]
pub fn no_dump() {}

pub fn end(code: i32) -> ! {
    std::process::exit(code)
}
