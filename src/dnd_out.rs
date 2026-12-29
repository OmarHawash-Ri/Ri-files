// SPDX-License-Identifier: LicenseRef-Ri-Files
// Ri Files, made by Ri (Omar) - https://github.com/OmarHawash-Ri - Copyright (c) 2026. See LICENSE: free to use and build on with credit; copying parts into other projects or AI training is not allowed. [ri-files:OmarHawash-Ri:7f3a91c2]
//! Drag files *out* of the window into other apps (Wayland). winit cannot start a drag, so we attach our own
//! data-device to the same Wayland connection: it learns the latest button serial and starts a `text/uri-list` drag
//! from the app's surface when the pointer leaves the window with files held.
use raw_window_handle::{HasDisplayHandle, HasWindowHandle, RawDisplayHandle, RawWindowHandle};
use std::{
    io::Write,
    os::fd::OwnedFd,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, AtomicU32, Ordering::Relaxed},
        Arc, Mutex,
    },
};
use wayland_backend::client::{Backend, ObjectId};
use wayland_client::{
    event_created_child,
    globals::{registry_queue_init, GlobalListContents},
    protocol::{wl_data_device, wl_data_device_manager, wl_data_offer, wl_data_source, wl_pointer, wl_registry, wl_seat, wl_surface},
    Connection, Dispatch, Proxy, QueueHandle, WEnum,
};

struct St { serial: Arc<AtomicU32>, data: Arc<Mutex<Vec<u8>>>, active: Arc<AtomicBool>, notify: crate::jobs::Notify }

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for St { fn event(_: &mut Self, _: &wl_registry::WlRegistry, _: wl_registry::Event, _: &GlobalListContents, _: &Connection, _: &QueueHandle<Self>) {} }
impl Dispatch<wl_seat::WlSeat, ()> for St { fn event(_: &mut Self, _: &wl_seat::WlSeat, _: wl_seat::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {} }
impl Dispatch<wl_data_device_manager::WlDataDeviceManager, ()> for St { fn event(_: &mut Self, _: &wl_data_device_manager::WlDataDeviceManager, _: wl_data_device_manager::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {} }
impl Dispatch<wl_data_offer::WlDataOffer, ()> for St { fn event(_: &mut Self, _: &wl_data_offer::WlDataOffer, _: wl_data_offer::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {} }
impl Dispatch<wl_data_device::WlDataDevice, ()> for St {
    fn event(_: &mut Self, _: &wl_data_device::WlDataDevice, _: wl_data_device::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
    event_created_child!(St, wl_data_device::WlDataDevice, [wl_data_device::EVT_DATA_OFFER_OPCODE => (wl_data_offer::WlDataOffer, ())]);
}
impl Dispatch<wl_pointer::WlPointer, ()> for St {
    fn event(s: &mut Self, _: &wl_pointer::WlPointer, ev: wl_pointer::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        if let wl_pointer::Event::Button { serial, state: WEnum::Value(wl_pointer::ButtonState::Pressed), .. } = ev { s.serial.store(serial, Relaxed); }
    }
}
impl Dispatch<wl_data_source::WlDataSource, ()> for St {
    fn event(s: &mut Self, _: &wl_data_source::WlDataSource, ev: wl_data_source::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        match ev {
            wl_data_source::Event::Send { fd, .. } => { let fd: OwnedFd = fd; let mut f = std::fs::File::from(fd); if let Ok(d) = s.data.lock() { let _ = f.write_all(&d); } }
            wl_data_source::Event::Cancelled | wl_data_source::Event::DndFinished => s.active.store(false, Relaxed),
            _ => {}
        }
    }
}

pub struct DndOut {
    conn: Connection,
    qh: QueueHandle<St>,
    mgr: wl_data_device_manager::WlDataDeviceManager,
    device: wl_data_device::WlDataDevice,
    surface: wl_surface::WlSurface,
    serial: Arc<AtomicU32>,
    data: Arc<Mutex<Vec<u8>>>,
    active: Arc<AtomicBool>,
    source: Mutex<Option<wl_data_source::WlDataSource>>,
}

impl DndOut {
    /// Only on Wayland; `None` elsewhere (X11 sessions keep the clipboard route).
    pub fn new(frame: &eframe::Frame, notify: crate::jobs::Notify) -> Option<DndOut> {
        if std::env::var_os("RI_NO_DND_OUT").is_some() { return None; }
        let RawDisplayHandle::Wayland(wd) = frame.display_handle().ok()?.as_raw() else { return None };
        let RawWindowHandle::Wayland(ww) = frame.window_handle().ok()?.as_raw() else { return None };
        let backend = unsafe { Backend::from_foreign_display(wd.display.as_ptr() as *mut _) };
        let conn = Connection::from_backend(backend);
        let (globals, mut queue) = registry_queue_init::<St>(&conn).ok()?;
        let qh = queue.handle();
        let seat: wl_seat::WlSeat = globals.bind(&qh, 1..=5, ()).ok()?;
        let mgr: wl_data_device_manager::WlDataDeviceManager = globals.bind(&qh, 1..=3, ()).ok()?;
        let _pointer = seat.get_pointer(&qh, ());
        let device = mgr.get_data_device(&seat, &qh, ());
        let id = unsafe { ObjectId::from_ptr(wl_surface::WlSurface::interface(), ww.surface.as_ptr() as *mut _) }.ok()?;
        let surface = wl_surface::WlSurface::from_id(&conn, id).ok()?;
        let (serial, data, active) = (Arc::new(AtomicU32::new(0)), Arc::new(Mutex::new(Vec::new())), Arc::new(AtomicBool::new(false)));
        let mut st = St { serial: serial.clone(), data: data.clone(), active: active.clone(), notify: notify.clone() };
        // Events for this queue arrive whenever anyone reads the socket; dispatch them, then wake the UI loop so winit
        // handles whatever it received in the same read.
        // Waking the UI after *every* read would feed on itself (each redraw makes the compositor send frame callbacks,
        // which wake this thread, which asks for another redraw): the app would redraw at vsync forever while idle.
        // Real events for this queue always wake the UI. A read that brought nothing for us may still have taken events
        // meant for winit (keys, resize); when the UI has been idle wake it at once, and while frames are running give it
        // one delayed wake-up, but never two within 150 ms, which is what breaks the loop.
        std::thread::spawn(move || {
            let mut last_trailing = 0u64;
            loop {
                match queue.blocking_dispatch(&mut st) {
                    Err(_) => break,
                    Ok(n) if n > 0 => (st.notify)(),
                    Ok(_) if idle_ms() > 50 => (st.notify)(),
                    Ok(_) => {
                        if now_ms().saturating_sub(last_trailing) > 150 {
                            last_trailing = now_ms();
                            std::thread::sleep(std::time::Duration::from_millis(40));
                            (st.notify)();
                        }
                    }
                }
            }
        });
        let _ = conn.flush();
        Some(DndOut { conn, qh, mgr, device, surface, serial, data, active, source: Mutex::new(None) })
    }

    pub fn busy(&self) -> bool { self.active.load(Relaxed) }

    /// Starts a drag of `paths`. False when no button press has been seen yet.
    pub fn start(&self, paths: &[PathBuf]) -> bool {
        let serial = self.serial.load(Relaxed);
        if serial == 0 { eprintln!("ri-files: drag-out: no pointer button serial yet"); }
        if serial == 0 || self.busy() || paths.is_empty() { return false; }
        let text: String = paths.iter().map(|p| crate::fmservice::to_uri(p) + "\r\n").collect();
        if let Ok(mut d) = self.data.lock() { *d = text.into_bytes(); }
        let src = self.mgr.create_data_source(&self.qh, ());
        src.offer("text/uri-list".into());
        src.offer("text/plain;charset=utf-8".into());
        src.offer("text/plain".into());
        src.set_actions(wl_data_device_manager::DndAction::Copy | wl_data_device_manager::DndAction::Move);
        self.device.start_drag(Some(&src), &self.surface, None, serial);
        let _ = self.conn.flush();
        if let Ok(mut s) = self.source.lock() { *s = Some(src); }
        self.active.store(true, Relaxed);
        true
    }
}

static EPOCH: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
static LAST_FRAME_MS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
fn now_ms() -> u64 { EPOCH.get_or_init(std::time::Instant::now).elapsed().as_millis() as u64 }
/// Called once per UI frame.
pub fn frame_tick() { LAST_FRAME_MS.store(now_ms(), std::sync::atomic::Ordering::Relaxed); }
/// Milliseconds since the last UI frame.
fn idle_ms() -> u64 { now_ms().saturating_sub(LAST_FRAME_MS.load(std::sync::atomic::Ordering::Relaxed)) }
