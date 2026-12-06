use std::path::Path;

pub(crate) fn is_gone(pid: u32) -> bool {
    !Path::new(&format!("/proc/{pid}")).exists()
}

pub(crate) fn let_to_front(_: u32) -> std::io::Result<()> {
    Ok(())
}
