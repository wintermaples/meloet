use std::path::Path;

/// The physical cores of the online CPUs, from sysfs.
pub(super) fn physical_cores() -> Option<usize> {
    cores_in(Path::new("/sys/devices/system/cpu"))
}

/// The (package, die, core) triples of the online CPUs under `cpu` (the sysfs folder).
fn cores_in(cpu: &Path) -> Option<usize> {
    let read = |path: &Path| -> Option<String> {
        Some(std::fs::read_to_string(path).ok()?.trim().to_owned())
    };
    let mut cores = Vec::new();
    for entry in std::fs::read_dir(cpu).ok()?.flatten() {
        let name = entry.file_name();
        let Some(number) = name.to_str().and_then(|n| n.strip_prefix("cpu")) else {
            continue;
        };
        if number.is_empty() || !number.bytes().all(|b| b.is_ascii_digit()) {
            continue;
        }
        let dir = entry.path();
        // cpu0 often has no `online`: it cannot be taken off.
        if read(&dir.join("online")).is_some_and(|on| on == "0") {
            continue;
        }
        let topology = dir.join("topology");
        let Some(core) = read(&topology.join("core_id")) else {
            continue;
        };
        let package = read(&topology.join("physical_package_id")).unwrap_or_default();
        let die = read(&topology.join("die_id")).unwrap_or_default();
        let key = (package, die, core);
        if !cores.contains(&key) {
            cores.push(key);
        }
    }
    (!cores.is_empty()).then_some(cores.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn physical_cores_from_a_made_up_sysfs() {
        let dir = crate::settings::temp_dir("cpus");
        let cpu = |n: usize, package: &str, core: &str, online: Option<&str>| {
            let topology = dir.join(format!("cpu{n}")).join("topology");
            std::fs::create_dir_all(&topology).unwrap();
            std::fs::write(topology.join("physical_package_id"), package).unwrap();
            std::fs::write(topology.join("core_id"), format!("{core}\n")).unwrap();
            if let Some(online) = online {
                std::fs::write(dir.join(format!("cpu{n}")).join("online"), online).unwrap();
            }
        };
        // Two packages of two cores with two threads each; one thread off; one core off.
        cpu(0, "0", "0", None);
        cpu(1, "0", "1", Some("1"));
        cpu(2, "0", "0", Some("1"));
        cpu(3, "0", "1", Some("0"));
        cpu(4, "1", "0", Some("1"));
        cpu(5, "1", "1", Some("0"));
        std::fs::create_dir_all(dir.join("cpufreq")).unwrap();
        std::fs::create_dir_all(dir.join("cpuidle")).unwrap();
        assert_eq!(cores_in(&dir), Some(3));
        assert_eq!(cores_in(&dir.join("none")), None);
        assert_eq!(cores_in(&dir.join("cpufreq")), None);
    }
}
