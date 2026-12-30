//! Bluetooth devices that are connected, and their batteries.
//!
//! Windows knows this from the devices themselves. It is only read when the notch opens
//! or when a device comes or goes, and on a thread of its own.

use std::sync::{Arc, Mutex, PoisonError};

use windows::Win32::Devices::DeviceAndDriverInstallation::*;
use windows::Win32::Devices::Properties::DEVPROPTYPE;
use windows::Win32::Foundation::DEVPROPKEY;
use windows::core::{GUID, HSTRING, PCWSTR};

use crate::media::Bell;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Gadget {
    pub name: String,
    /// Not every device tells it.
    pub percent: Option<u8>,
}

const fn key(guid: u128, number: u32) -> DEVPROPKEY {
    DEVPROPKEY { fmtid: GUID::from_u128(guid), pid: number }
}

const CONTAINER: DEVPROPKEY = key(0x8c7ed206_3f8a_4827_b3ab_ae9e1faefc6c, 2);
const FRIENDLY: DEVPROPKEY = key(0xa45c254e_df1c_4efd_8020_67d146a850e0, 14);
const CONNECTED: DEVPROPKEY = key(0x83da6326_97a6_4088_9453_a1923f573b29, 15);
const BATTERY: DEVPROPKEY = key(0x104ea319_6ee2_4701_bd47_8ddbf425bbe5, 2);

/// What one entry of the device list says. A gadget has several of them.
#[derive(Clone, Debug, Default, PartialEq)]
struct Node {
    container: u128,
    /// The entry of the device itself, not of something it can do.
    main: bool,
    name: String,
    connected: bool,
    percent: Option<u8>,
}

/// One gadget for each container that is connected.
fn gather(nodes: &[Node]) -> Vec<Gadget> {
    let mut all: Vec<_> = nodes
        .iter()
        .filter(|node| node.main && node.connected && !node.name.is_empty())
        .map(|main| {
            let own = nodes.iter().filter(|node| node.container == main.container);
            let percent = own.filter_map(|node| node.percent).find(|percent| (1..=100).contains(percent));
            Gadget { name: main.name.clone(), percent }
        })
        .collect();
    // The ones with a battery first, as there is not room for many.
    all.sort_by(|a, b| b.percent.is_some().cmp(&a.percent.is_some()).then_with(|| a.name.cmp(&b.name)));
    all.dedup();
    all
}

fn read() -> Vec<Gadget> {
    let mut nodes = Vec::new();
    for kind in ["BTHENUM", "BTHLE", "BTHLEDEVICE", "BTHHFENUM"] {
        let filter = HSTRING::from(kind);
        let how = CM_GETIDLIST_FILTER_ENUMERATOR | CM_GETIDLIST_FILTER_PRESENT;
        let mut size = 0;
        // SAFETY: the out pointer is to a local, and the buffer has the size asked for.
        let list = unsafe {
            if CM_Get_Device_ID_List_SizeW(&mut size, &filter, how) != CR_SUCCESS || size < 2 {
                continue;
            }
            let mut list = vec![0u16; size as usize];
            if CM_Get_Device_ID_ListW(&filter, &mut list, how) != CR_SUCCESS {
                continue;
            }
            list
        };
        for id in list.split(|letter| *letter == 0).filter(|id| !id.is_empty()) {
            let mut text = id.to_vec();
            text.push(0);
            let mut node = 0;
            // SAFETY: the name ends with a zero and outlives the call.
            let found = unsafe {
                CM_Locate_DevNodeW(&mut node, PCWSTR(text.as_ptr()), CM_LOCATE_DEVNODE_NORMAL) == CR_SUCCESS
            };
            if !found {
                continue;
            }
            let guid = property(node, &CONTAINER).try_into().map_or(0, u128::from_le_bytes);
            let name = property(node, &FRIENDLY);
            let name: Vec<_> = name.as_chunks::<2>().0.iter().map(|pair| u16::from_le_bytes(*pair)).collect();
            nodes.push(Node {
                container: guid,
                main: String::from_utf16_lossy(id).to_uppercase().contains(r"\DEV_"),
                name: String::from_utf16_lossy(&name).trim_end_matches('\0').to_owned(),
                // Yes is -1 in this list.
                connected: property(node, &CONNECTED).first().is_some_and(|yes| *yes != 0),
                percent: property(node, &BATTERY).first().copied(),
            });
        }
    }
    gather(&nodes)
}

fn property(node: u32, key: &DEVPROPKEY) -> Vec<u8> {
    let mut data = vec![0u8; 512];
    let (mut kind, mut size) = (DEVPROPTYPE::default(), data.len() as u32);
    // SAFETY: the buffer has the size given.
    let read =
        unsafe { CM_Get_DevNode_PropertyW(node, key, &mut kind, Some(data.as_mut_ptr()), &mut size, 0) };
    data.truncate(if read == CR_SUCCESS { size as usize } else { 0 });
    data
}

#[derive(Default)]
struct Shared {
    all: Vec<Gadget>,
    /// One is being read. Asking again meanwhile makes it read once more.
    busy: bool,
    again: bool,
}

pub struct Gadgets {
    shared: Arc<Mutex<Shared>>,
    bell: Bell,
}

impl Gadgets {
    pub fn new(bell: Bell) -> Self {
        Self { shared: Arc::default(), bell }
    }

    /// Looks again, and rings if something is different.
    pub fn look(&self) {
        {
            let mut shared = self.shared.lock().unwrap_or_else(PoisonError::into_inner);
            if std::mem::replace(&mut shared.busy, true) {
                shared.again = true;
                return;
            }
        }
        let (shared, bell) = (self.shared.clone(), self.bell);
        std::thread::spawn(move || {
            loop {
                let all = read();
                let mut shared = shared.lock().unwrap_or_else(PoisonError::into_inner);
                if shared.all != all {
                    shared.all = all;
                    bell.ring();
                }
                if !std::mem::take(&mut shared.again) {
                    shared.busy = false;
                    return;
                }
            }
        });
    }

    pub fn now(&self) -> Vec<Gadget> {
        self.shared.lock().unwrap_or_else(PoisonError::into_inner).all.clone()
    }
}

/// The one that has just come, if there was a list before.
pub fn arrived(before: &[Gadget], now: &[Gadget]) -> Option<Gadget> {
    now.iter().find(|new| !before.iter().any(|old| old.name == new.name)).cloned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_gadget_is_gathered_from_its_entries() {
        let node = |container, main, name: &str, connected, percent| Node {
            container,
            main,
            name: name.into(),
            connected,
            percent,
        };
        let nodes = [
            node(1, true, "Buds", true, None),
            node(1, false, "Buds Hands-Free", false, Some(86)),
            node(2, true, "Mouse", true, None),
            node(3, true, "Old speaker", false, Some(50)),
            // Says nothing useful.
            node(4, true, "Pen", true, Some(0)),
            // Some devices are in the list twice, for the old and the new way to talk.
            node(1, true, "Buds", true, None),
        ];
        let gadget = |name: &str, percent| Gadget { name: name.into(), percent };
        let all = gather(&nodes);
        assert_eq!(all, [gadget("Buds", Some(86)), gadget("Mouse", None), gadget("Pen", None)]);
        assert_eq!(arrived(&all[1..], &all), Some(gadget("Buds", Some(86))));
        assert_eq!((arrived(&all, &all[..1]), arrived(&all, &all)), (None, None));
    }

    #[test]
    fn the_devices_of_any_pc_can_be_read() {
        assert!(read().iter().all(|gadget| !gadget.name.is_empty()));
    }
}
