use sysinfo::Disks;

#[derive(Debug, Clone)]
pub struct DiskOverview {
    pub name: String,
    pub mount_point: String,
    pub total_bytes: u64,
    pub available_bytes: u64,
}

impl DiskOverview {
    pub fn used_bytes(&self) -> u64 {
        self.total_bytes.saturating_sub(self.available_bytes)
    }
}

pub fn disk_overview() -> Option<DiskOverview> {
    let disks = Disks::new_with_refreshed_list();
    let preferred = disks.list().iter().find(|disk| {
        let mount = disk.mount_point().to_string_lossy();
        mount == "/" || mount == "/System/Volumes/Data"
    });
    let disk = preferred.or_else(|| disks.list().first())?;

    Some(DiskOverview {
        name: disk.name().to_string_lossy().into_owned(),
        mount_point: disk.mount_point().to_string_lossy().into_owned(),
        total_bytes: disk.total_space(),
        available_bytes: disk.available_space(),
    })
}
