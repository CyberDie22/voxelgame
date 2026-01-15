mod input;
mod math;
mod graphics {
    pub(crate) mod camera;
    pub(crate) mod shaders;
    pub(crate) mod opengl;
    pub(crate) mod mesh;
    pub(crate) mod vertex;
    pub(crate) mod texture_atlas;
}
mod world {
    pub(crate) mod world;
    pub(crate) mod chunk;
    pub(crate) mod block;
}

use std::cell::RefCell;
use std::ffi::{CStr, CString};
use std::rc::Rc;
use glutin::config::{Config, ConfigTemplateBuilder, GetGlConfig};
use glutin::context::{ContextApi, ContextAttributesBuilder, NotCurrentContext, PossiblyCurrentContext, Version};
use glutin::display::GetGlDisplay;
use glutin::surface::{Surface, WindowSurface};
use glutin_winit::{DisplayBuilder, GlWindow};
use glutin::prelude::*;
use log4rs::append::console::ConsoleAppender;
use log4rs::config::Appender;
use log4rs::encode::pattern::PatternEncoder;
use log::{debug, error, info};
use nalgebra::{Matrix4, Vector1, Vector2, Vector3};
use winit::application::ApplicationHandler;
use winit::event::{DeviceEvent, DeviceId, ElementState, MouseButton, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::raw_window_handle::HasWindowHandle;
use winit::window::{CursorGrabMode, Window, WindowAttributes, WindowId};
use nalgebra_glm as glm;
use winit::dpi::{PhysicalPosition, PhysicalSize};
use crate::graphics::camera::Camera;
use crate::graphics::opengl;
use crate::graphics::shaders::ShaderProgram;
use crate::graphics::mesh::Mesh;
use crate::graphics::texture_atlas::TextureAtlas;
use crate::input::{Input, InputType};
use crate::world::block::BlockType;
use crate::world::world::World;

#[allow(unsafe_op_in_unsafe_fn)]
mod gl {
    include!(concat!(env!("OUT_DIR"), "/gl_bindings.rs"));
}

fn init_logger() {
    let stdout = ConsoleAppender::builder()
        .encoder(Box::new(PatternEncoder::new("{h([{d(%Y-%m-%d %H:%M:%S %Z)(utc)}] [{M}] [{l}])} - {m}{n}")))
        .build();

    let config = log4rs::Config::builder()
        .appender(Appender::builder().build("stdout", Box::new(stdout)))
        .build(log4rs::config::Root::builder().appender("stdout").build(log::LevelFilter::Trace))
        .unwrap();

    log4rs::init_config(config).unwrap();
}

fn main() {
    init_logger();

    let event_loop = EventLoop::new().unwrap();
    event_loop.set_control_flow(ControlFlow::Poll);

    debug!("Creating application");

    let config_template = ConfigTemplateBuilder::new()
        .with_alpha_size(8)
        .with_transparency(cfg!(cgl_backend)); // enable transparency on macOS

    let display_builder = DisplayBuilder::new()
        .with_window_attributes(Some(window_attributes()));

    let mut app = VoxelGame::new(config_template, display_builder);
    event_loop.run_app(&mut app).unwrap();
}

struct AppState {
    window: Window,
    gl_surface: Surface<WindowSurface>,
}

struct VoxelGame {
    config_template: ConfigTemplateBuilder,
    gl_display: Option<Box<DisplayBuilder>>,
    app_state: Option<AppState>,
    gl_context: Option<PossiblyCurrentContext>,
    renderer: Option<Renderer>,
    world: World,
    input: Input,
    last_frame_time: std::time::Instant,
    frame_count: u64,
    last_frame_rate: std::time::Instant,
}

impl VoxelGame {
    pub fn new(config_template: ConfigTemplateBuilder, display_builder: DisplayBuilder) -> Self {
        let mut world = World::new();
        world.set_block_type(Vector3::new(0, 0, 0), BlockType::Grass);
        world.set_block_type(Vector3::new(1, 0, 0), BlockType::Grass);
        Self {
            config_template,
            gl_display: Some(Box::new(display_builder)),
            app_state: None,
            gl_context: None,
            renderer: None,
            world,
            input: Input::new(),
            last_frame_time: std::time::Instant::now(),
            frame_count: 0,
            last_frame_rate: std::time::Instant::now(),
        }
    }
}

impl ApplicationHandler for VoxelGame {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        debug!("Resumed, creating window");
        let (window, gl_config) = match &self.gl_display {
            Some(display_builder) => {
                let (window, gl_config) = match display_builder.clone().build(
                    event_loop,
                    self.config_template.clone(),
                    opengl::config_picker,
                ) {
                    Ok((window, gl_config)) => (window.unwrap(), gl_config),
                    Err(err) => {
                        error!("Failed to create window: {}", err);
                        event_loop.exit();
                        return;
                    }
                };

                debug!("Picked config with {} samples", gl_config.num_samples());

                self.gl_display = None;

                self.gl_context = Some(opengl::create_context(&window, &gl_config).unwrap_or_else(|e| panic!("Failed to create OpenGL context: {}", e)).treat_as_possibly_current());

                (window, gl_config)
            },
            None => {
                debug!("Recreating window");

                let gl_config = self.gl_context.as_ref().unwrap().config();

                match glutin_winit::finalize_window(event_loop, window_attributes(), &gl_config) {
                    Ok(window) => (window, gl_config),
                    Err(err) => {
                        error!("Failed to recreate window: {}", err);
                        event_loop.exit();
                        return;
                    }
                }
            }
        };

        window.set_cursor_position(PhysicalPosition::new(800.0, 600.0)).expect("Failed to set cursor position");
        window.set_cursor_grab(CursorGrabMode::Locked).expect("Failed to grab cursor");
        window.set_cursor_visible(false);

        let window_attrs = window
            .build_surface_attributes(Default::default())
            .expect("Failed to build surface attributes");
        let gl_surface = unsafe { gl_config.display().create_window_surface(&gl_config, &window_attrs).unwrap() };

        let gl_context = self.gl_context.as_ref().unwrap();
        gl_context.make_current(&gl_surface).unwrap();

        self.renderer.get_or_insert_with(|| Renderer::new(&self.gl_context.as_ref().unwrap().display()));
        self.app_state = Some(AppState { window, gl_surface });
    }

    fn suspended(&mut self, event_loop: &ActiveEventLoop) {
        info!("Suspended, destroying window");

        self.app_state = None;
        self.gl_context = Some(self.gl_context.take().unwrap().make_not_current().unwrap().treat_as_possibly_current());
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, window_id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => {
                debug!("Window was closed, exiting.");
                event_loop.exit();
            },
            WindowEvent::KeyboardInput { device_id, event, is_synthetic } => {
                self.input.handle_keyboard_event(&event);
            },
            WindowEvent::MouseInput { device_id, state, button } => {
                self.input.handle_mouse_event(&button, &state);
            }
            _ => ()
        }
    }

    fn device_event(&mut self, event_loop: &ActiveEventLoop, device_id: DeviceId, event: DeviceEvent) {
        match event {
            DeviceEvent::MouseMotion { delta } => {
                self.renderer.as_mut().unwrap().camera.handle_mouse_delta((delta.0, -delta.1)); // Invert Y axis
            }
            _ => ()
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let delta_time = self.last_frame_time.elapsed();
        self.last_frame_time = std::time::Instant::now();

        self.frame_count += 1;
        let duration = std::time::Instant::now().duration_since(self.last_frame_rate).as_secs_f32();
        if duration >= 1.0 {
            let fps = self.frame_count as f32 / duration;
            self.frame_count = 0;
            self.last_frame_rate = std::time::Instant::now();
            info!("FPS: {:.2}", fps);
        }

        if let Some(AppState { window, gl_surface }) = self.app_state.as_ref() {
            let gl_context = self.gl_context.as_ref().unwrap();
            let renderer = self.renderer.as_mut().unwrap();

            const CAMERA_SPEED: f32 = 5.0;
            let xz_front_vector = renderer.camera.get_xz_front_vector();

            for (input, state, repeat) in self.input.get_input_states().iter() {
                match state {
                    ElementState::Pressed => {
                        match input {
                            InputType::Keyboard(PhysicalKey::Code(KeyCode::Escape)) => {
                                debug!("Escape key pressed, exiting application");
                                event_loop.exit();
                            }
                            InputType::Keyboard(PhysicalKey::Code(KeyCode::KeyW)) => {
                                renderer.camera.move_collided(CAMERA_SPEED * delta_time.as_secs_f32() * xz_front_vector, &mut self.world);
                            }
                            InputType::Keyboard(PhysicalKey::Code(KeyCode::KeyS)) => {
                                renderer.camera.move_collided(-(CAMERA_SPEED * delta_time.as_secs_f32() * xz_front_vector), &mut self.world);
                            }
                            InputType::Keyboard(PhysicalKey::Code(KeyCode::KeyA)) => {
                                renderer.camera.move_collided(-(CAMERA_SPEED * delta_time.as_secs_f32() * glm::cross(&xz_front_vector, &renderer.camera.up)), &mut self.world);
                            }
                            InputType::Keyboard(PhysicalKey::Code(KeyCode::KeyD)) => {
                                renderer.camera.move_collided(CAMERA_SPEED * delta_time.as_secs_f32() * glm::cross(&xz_front_vector, &renderer.camera.up), &mut self.world);
                            }
                            InputType::Keyboard(PhysicalKey::Code(KeyCode::Space)) => {
                                renderer.camera.move_collided(CAMERA_SPEED * delta_time.as_secs_f32() * renderer.camera.up, &mut self.world);
                            }
                            InputType::Keyboard(PhysicalKey::Code(KeyCode::ShiftLeft)) => {
                                renderer.camera.move_collided(-(CAMERA_SPEED * delta_time.as_secs_f32() * renderer.camera.up), &mut self.world);
                            }
                            _ => {
                                if *repeat {
                                    // debug!("Key {:?} held", key);
                                } else {
                                    // debug!("Key {:?} pressed", key);
                                    match input {
                                        InputType::Keyboard(PhysicalKey::Code(KeyCode::KeyL)) => {
                                            window.set_cursor_grab(CursorGrabMode::Locked).expect("Failed to grab cursor");
                                        }
                                        InputType::Keyboard(PhysicalKey::Code(KeyCode::KeyU)) => {
                                            window.set_cursor_grab(CursorGrabMode::None).expect("Failed to ungrab cursor");
                                        }
                                        InputType::Mouse(MouseButton::Left) => {
                                            let raycast = self.world.raycast(
                                                renderer.camera.position,
                                                renderer.camera.front,
                                                10.0,
                                            );
                                            if let Some((target, _)) = raycast {
                                                self.world.set_block_type(target, BlockType::Air);
                                            }
                                        }
                                        InputType::Mouse(MouseButton::Right) => {
                                            let raycast = self.world.raycast(
                                                renderer.camera.position,
                                                renderer.camera.front,
                                                10.0,
                                            );
                                            if let Some((target, last_move)) = raycast {
                                                self.world.set_block_type(Vector3::new(
                                                    (target.x as f32 + last_move.x).floor() as i32,
                                                    (target.y as f32 + last_move.y).floor() as i32,
                                                    (target.z as f32 + last_move.z).floor() as i32,
                                                ), BlockType::Grass);
                                            }
                                        }
                                        _ => {}
                                    }
                                }
                            }
                        }
                    }
                    ElementState::Released => {
                        // debug!("Key {:?} released", key);
                    }
                }
            }
            self.input.last_inputs = self.input.held_inputs.clone();

            renderer.camera.calculate_front_vector();

            renderer.draw(window, &mut self.world);
            window.request_redraw();

            gl_surface.swap_buffers(gl_context).unwrap();
        }
    }

    fn exiting(&mut self, event_loop: &ActiveEventLoop) {
        info!("Application shutting down");

        // Nvidia wayland driver bug workaround
        let _gl_display = self.gl_context.take().unwrap().display();

        self.app_state = None;

        #[cfg(egl_backend)]
        if let glutin::display::Display::Egl(display) = _gl_display {
            unsafe { display.terminate() }
        }
    }
}

fn window_attributes() -> WindowAttributes {
    Window::default_attributes()
        .with_transparent(true)
        .with_title("Voxel Game")
        .with_inner_size(PhysicalSize::new(1600, 1200))
}

struct Renderer {
    gl: gl::Gl,
    shader_program: ShaderProgram,
    camera: Camera,
    texture_atlas: Rc<RefCell<TextureAtlas>>,
}

const VERTEX_SHADER_SOURCE: &str = include_str!("shader.glsl");
const FRAGMENT_SHADER_SOURCE: &str = include_str!("fragment.glsl");

impl Renderer {
    fn new<D: GlDisplay>(gl_display: &D) -> Self {
        let gl = gl::Gl::load_with(|symbol| {
            let symbol = CString::new(symbol).unwrap();
            gl_display.get_proc_address(symbol.as_c_str()).cast()
        });

        if let Some(renderer) = get_gl_string(&gl, gl::RENDERER) {
            info!("OpenGL Renderer: {}", renderer.to_str().unwrap());
        }

        if let Some(version) = get_gl_string(&gl, gl::VERSION) {
            info!("OpenGL Version: {}", version.to_str().unwrap());
        }

        if let Some(shaders_version) = get_gl_string(&gl, gl::SHADING_LANGUAGE_VERSION) {
            info!("OpenGL Shading Language Version: {}", shaders_version.to_str().unwrap());
        }
        
        let texture_atlas = Rc::new(RefCell::new(TextureAtlas::new()));
        texture_atlas.borrow_mut().add_texture("grass".to_string(), "textures/grass.png".to_string()).expect("Failed to add texture to texture atlas");

        let mut this = Self {
            shader_program: ShaderProgram::new(gl.clone(), VERTEX_SHADER_SOURCE, FRAGMENT_SHADER_SOURCE).unwrap(),
            gl,
            camera: Camera::new(),
            texture_atlas
        };
        this.init();
        this
    }

    fn init(&mut self) {
        unsafe {
            self.gl.Enable(gl::DEPTH_TEST);
        }
    }

    fn draw(&mut self, window: &Window, world: &mut World) {
        unsafe {
            self.gl.ClearColor(0.2, 0.3, 0.3, 1.0);
            self.gl.Clear(gl::COLOR_BUFFER_BIT | gl::DEPTH_BUFFER_BIT);

            self.shader_program.gl_use();

            let view = self.camera.get_view_matrix();

            let window_size = window.inner_size();
            let projection = glm::perspective(window_size.width as f32 / window_size.height as f32, math::radians(45.0), 0.1, 100.0);

            self.shader_program.set_matrix4f_uniform("view", &view).expect("Failed to set view matrix uniform");
            self.shader_program.set_matrix4f_uniform("projection", &projection).expect("Failed to set projection matrix uniform");

            world.draw(self.texture_atlas.clone(), &mut self.shader_program, self.gl.clone()).expect("Failed to draw world mesh");
            self.gl.BindVertexArray(0);
        }
    }
}

fn get_gl_string(gl: &gl::Gl, variant: gl::types::GLenum) -> Option<&'static CStr> {
    unsafe {
        let s = gl.GetString(variant);
        (!s.is_null()).then(|| CStr::from_ptr(s.cast()))
    }
}