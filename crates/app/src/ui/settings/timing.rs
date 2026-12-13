//! Offset editing and calibration launch; no changes to calibration math.
use egui_sdl3::egui;
use super::components as c;
use super::super::{gameplay::Options,icons::Icon,navigation::controller::NavFrame,settings_nav::{self as n,SettingsNav},theme::Theme,widgets as qw};
pub fn draw(ui:&mut egui::Ui,t:&Theme,o:&mut Options,nav:&mut SettingsNav,frame:&NavFrame)->bool{
    c::section(ui,t,"TIMING OFFSETS","Real-time milliseconds. Positive values advance the corresponding timing relative to audio.");
    nav.row(n::TIMING);
    ui.push_id("global-offset",|ui|c::row(ui,t,"Global Offset","Adjust judgment and note timing.",|ui|nav.offset(frame,ui,t,n::id("global-offset"),"Global Offset",&mut o.offset_ms,n::id("global-reset"))));
    nav.row(n::TIMING);
    ui.push_id("visual-offset",|ui|c::row(ui,t,"Visual Offset","Adjust note rendering only; judgment timing is unchanged.",|ui|nav.offset(frame,ui,t,n::id("visual-offset"),"Visual Offset",&mut o.visual_offset_ms,n::id("visual-reset"))));
    ui.separator();ui.add_space(c::ROW_GAP);
    c::section(ui,t,"CALIBRATION","");
    nav.row(n::TIMING);
    c::row(ui,t,"Audio & visual calibration","Measure timing offsets using the interactive calibration test.",|ui|{
        let r=qw::action_button(ui,t,Icon::Target,"Calibrate",true);
        nav.button(frame,ui,t,n::TIMING,n::id("calibrate"),r)
    })
}
