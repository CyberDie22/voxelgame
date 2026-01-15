use std::collections::{HashSet};
use winit::event::{ElementState, KeyEvent, MouseButton};
use winit::keyboard::{PhysicalKey};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum InputType {
    Keyboard(PhysicalKey),
    Mouse(MouseButton),
}

pub struct Input {
    pub held_inputs: HashSet<InputType>,
    pub last_inputs: HashSet<InputType>
}

impl Input {
    pub fn new() -> Self {
        Self {
            held_inputs: HashSet::new(),
            last_inputs: HashSet::new()
        }
    }

    pub fn handle_keyboard_event(&mut self, event: &KeyEvent) {
        match event.state {
            ElementState::Pressed => { self.held_inputs.insert(InputType::Keyboard(event.physical_key)); },
            ElementState::Released => { self.held_inputs.remove(&InputType::Keyboard(event.physical_key)); },
        }
    }

    pub fn handle_mouse_event(&mut self, button: &MouseButton, state: &ElementState) {
        match state {
            ElementState::Pressed => { self.held_inputs.insert(InputType::Mouse(*button)); },
            ElementState::Released => { self.held_inputs.remove(&InputType::Mouse(*button)); },
        }
    }

    pub fn get_input_states(&self) -> HashSet<(InputType, ElementState, bool)> {
        let mut input_states: HashSet<(InputType, ElementState, bool)> = HashSet::new();
        for input in self.held_inputs.iter() {
            let state = ElementState::Pressed;
            let repeat = self.last_inputs.contains(input);
            input_states.insert((*input, state, repeat));
        }
        for input in self.last_inputs.iter() {
            if !self.held_inputs.contains(input) {
                let state = ElementState::Released;
                let repeat = false;
                input_states.insert((*input, state, repeat));
            }
        }
        input_states
    }
}