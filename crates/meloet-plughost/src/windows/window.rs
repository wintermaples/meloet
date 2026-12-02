//! Not supported yet: no window can be made here, so no plugin's window opens.

use std::convert::Infallible;

use crate::window::{FocusAt, WindowEvent};

pub struct Display(Infallible);

impl Display {
    pub fn open() -> Result<Display, String> {
        Err(meloet_os::unsupported().to_string())
    }

    pub fn broken(&self) -> bool {
        match self.0 {}
    }

    pub fn create(&self, _: &str) -> Result<u32, String> {
        match self.0 {}
    }

    pub fn show(&self, _: u32, _: (u32, u32), _: bool) {
        match self.0 {}
    }

    pub fn resize(&self, _: u32, _: (u32, u32), _: bool) {
        match self.0 {}
    }

    pub fn raise(&self, _: u32) {
        match self.0 {}
    }

    pub fn destroy(&self, _: u32) {
        match self.0 {}
    }

    pub fn child_size(&self, _: u32) -> Option<(u32, u32)> {
        match self.0 {}
    }

    pub fn clients(&self, _: u32) -> Vec<u32> {
        match self.0 {}
    }

    pub fn larger_than_screen(&self, _: u32, _: (u32, u32)) -> bool {
        match self.0 {}
    }

    pub fn events(&self, _: &mut Vec<WindowEvent>) {
        match self.0 {}
    }

    pub fn focus(&self, _: &[u32]) -> FocusAt {
        match self.0 {}
    }
}
