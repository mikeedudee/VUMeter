#![windows_subsystem = "windows"]
#![allow(non_snake_case)]

#[macro_use]
mod config;
mod audio;
mod ballistics;
mod device_watch;
mod dial;
mod dsp;
mod framebuffer;
mod geometry;
mod icon;
mod menu;
mod menu_help;
mod needle;
mod overlay;
mod persist;
mod profile;
mod raster;
mod scale;
mod startup;
mod state;
mod tray;
mod window;

fn main() {
    window::RunApplication();
}