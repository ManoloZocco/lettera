// On Windows a window of the console would open beside that of the app.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    lettera_desktop::run();
}
