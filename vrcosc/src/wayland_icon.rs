//! Gives the window its icon on Wayland, where winit can't.
//!
//! Otherwise the desktop looks for it in the `.desktop` file, which a copy that isn't installed doesn't have.
//! Desktops without the protocol for it keep doing that.

use eframe::egui::IconData;
use std::fs::File;
use std::io::{self, Write};
use std::os::fd::AsFd;
use wayland_client::backend::{Backend, ObjectId};
use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::{wl_buffer::WlBuffer, wl_registry::WlRegistry, wl_shm, wl_shm::WlShm, wl_shm_pool::WlShmPool};
use wayland_client::{Connection, Dispatch, Proxy, QueueHandle, delegate_noop};
use wayland_protocols::xdg::shell::client::xdg_toplevel::XdgToplevel;
use wayland_protocols::xdg::toplevel_icon::v1::client::{
    xdg_toplevel_icon_manager_v1::XdgToplevelIconManagerV1, xdg_toplevel_icon_v1::XdgToplevelIconV1,
};
use winit::platform::wayland::WindowExtWayland;
use winit::raw_window_handle::{HasDisplayHandle, RawDisplayHandle};

const ICONS: [&[u8]; 5] = [
    include_bytes!("../../packaging/icons/png/linux/icon-32.png"),
    include_bytes!("../../packaging/icons/png/linux/icon-48.png"),
    include_bytes!("../../packaging/icons/png/linux/icon-64.png"),
    include_bytes!("../../packaging/icons/png/linux/icon-128.png"),
    include_bytes!("../../packaging/icons/png/linux/icon-256.png"),
];

struct State;

impl Dispatch<WlRegistry, GlobalListContents> for State {
    fn event(
        _: &mut Self,
        _: &WlRegistry,
        _: <WlRegistry as Proxy>::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}
delegate_noop!(State: WlShmPool);
delegate_noop!(State: XdgToplevelIconV1);
delegate_noop!(State: ignore WlShm);
delegate_noop!(State: ignore WlBuffer);
delegate_noop!(State: ignore XdgToplevelIconManagerV1);

/// It shows from the next frame on.
pub fn set(window: &winit::window::Window) -> Result<(), Box<dyn std::error::Error>> {
    let Some(toplevel) = window.xdg_toplevel() else { return Ok(()) };
    let RawDisplayHandle::Wayland(display) = window.display_handle()?.as_raw() else { return Ok(()) };
    // SAFETY: both pointers are from winit, and valid while there's a window.
    let backend = unsafe { Backend::from_foreign_display(display.display.as_ptr().cast()) };
    let connection = Connection::from_backend(backend);
    // SAFETY: as above.
    let toplevel = unsafe { ObjectId::from_ptr(XdgToplevel::interface(), toplevel.as_ptr().cast()) }?;
    let toplevel = XdgToplevel::from_id(&connection, toplevel)?;

    let (globals, queue) = registry_queue_init::<State>(&connection)?;
    let handle = queue.handle();
    let Ok(manager) = globals.bind::<XdgToplevelIconManagerV1, _, _>(&handle, 1..=1, ()) else { return Ok(()) };
    let shm: WlShm = globals.bind(&handle, 1..=1, ())?;

    let icons = ICONS.iter().map(|png| eframe::icon_data::from_png_bytes(png)).collect::<Result<Vec<_>, _>>()?;
    let pixels: Vec<u8> = icons.iter().flat_map(argb).collect();
    let file = shared(&pixels)?;
    let pool = shm.create_pool(file.as_fd(), pixels.len() as i32, &handle, ());
    let icon = manager.create_icon(&handle, ());
    let (mut buffers, mut offset) = (Vec::new(), 0);
    for i in &icons {
        let (width, height) = (i.width as i32, i.height as i32);
        let buffer = pool.create_buffer(offset, width, height, width * 4, wl_shm::Format::Argb8888, &handle, ());
        icon.add_buffer(&buffer, 1);
        buffers.push(buffer);
        offset += width * height * 4;
    }
    manager.set_icon(&toplevel, Some(&icon));
    // The window keeps the icon. The buffers have to outlive the object for it.
    icon.destroy();
    buffers.iter().for_each(WlBuffer::destroy);
    pool.destroy();
    manager.destroy();
    connection.flush()?;
    Ok(())
}

/// Blue, green, red and alpha, with the colours multiplied by alpha.
fn argb(icon: &IconData) -> Vec<u8> {
    let pixel = |p: &[u8]| {
        let by_alpha = |c: u8| ((u16::from(c) * u16::from(p[3]) + 127) / 255) as u8;
        [by_alpha(p[2]), by_alpha(p[1]), by_alpha(p[0]), p[3]]
    };
    icon.rgba.chunks_exact(4).flat_map(pixel).collect()
}

/// A file only this program and the desktop can reach.
fn shared(data: &[u8]) -> io::Result<File> {
    let dir = dirs::runtime_dir().unwrap_or_else(std::env::temp_dir);
    let path = dir.join(format!("blurb-icon-{}", std::process::id()));
    let mut file = File::options().read(true).write(true).create_new(true).open(&path)?;
    std::fs::remove_file(&path)?;
    file.write_all(data)?;
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_pixels() {
        let icon = IconData { rgba: vec![255, 128, 0, 255, 255, 128, 0, 128, 9, 9, 9, 0], width: 3, height: 1 };
        assert_eq!(argb(&icon), [0, 128, 255, 255, 0, 64, 128, 128, 0, 0, 0, 0]);
    }

    #[test]
    fn icons_are_square() {
        for png in ICONS {
            let icon = eframe::icon_data::from_png_bytes(png).unwrap();
            assert_eq!(icon.width, icon.height);
        }
    }
}
