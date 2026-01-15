use std::ffi::c_void;
use glutin::config::Config;
use glutin::context::{ContextAttributesBuilder, NotCurrentContext};
use glutin::display::GetGlDisplay;
use glutin::prelude::*;
use thiserror::Error;
use winit::raw_window_handle::HasWindowHandle;
use winit::window::Window;
use crate::gl;

pub trait GlType {
    const GL_TYPE: gl::types::GLenum;
}

impl GlType for f32 {
    const GL_TYPE: gl::types::GLenum = gl::FLOAT;
}

impl GlType for f64 {
    const GL_TYPE: gl::types::GLenum = gl::DOUBLE;
}

impl GlType for i8 {
    const GL_TYPE: gl::types::GLenum = gl::BYTE;
}

impl GlType for u8 {
    const GL_TYPE: gl::types::GLenum = gl::UNSIGNED_BYTE;
}

impl GlType for i16 {
    const GL_TYPE: gl::types::GLenum = gl::SHORT;
}

impl GlType for u16 {
    const GL_TYPE: gl::types::GLenum = gl::UNSIGNED_SHORT;
}

impl GlType for i32 {
    const GL_TYPE: gl::types::GLenum = gl::INT;
}

impl GlType for u32 {
    const GL_TYPE: gl::types::GLenum = gl::UNSIGNED_INT;
}

#[derive(Error, Debug)]
pub enum GlConfigPickerError {
    #[error("No OpenGL config found")]
    NoConfigFound
}

pub fn config_picker(configs: Box<dyn Iterator<Item = Config> + '_>) -> Config {
    configs.reduce(|acc, config| { // pick the config with the highest number of samples and transparency support
        let transparency_check = config.supports_transparency().unwrap_or(false) && !acc.supports_transparency().unwrap_or(false);

        if transparency_check || config.num_samples() > acc.num_samples() {
            config
        } else {
            acc
        }
    }).expect("No OpenGL config found")
}

#[derive(Error, Debug)]
pub enum GlContextCreationError {
    #[error("Failed to create OpenGL context")]
    ContextCreationFailed
}

pub fn create_context(window: &Window, gl_config: &Config) -> Result<NotCurrentContext, GlContextCreationError> {
    let raw_window_handle = window.window_handle().ok().map(|handle| handle.as_raw());

    let ctx_attributes = ContextAttributesBuilder::new().build(raw_window_handle);

    let gl_display = gl_config.display();

    unsafe {
        gl_display.create_context(gl_config, &ctx_attributes).map_err(|_| GlContextCreationError::ContextCreationFailed)
    }
}


#[derive(Debug, PartialEq)]
pub enum GlErrors {
    NoError,
    InvalidEnum,
    InvalidValue,
    InvalidOperation,
    InvalidFramebufferOperation,
    OutOfMemory,
    StackOverflow, // TODO: for some reason these don't exist
    StackUnderflow,
    Unknown(u32),
}

impl From<u32> for GlErrors {
    fn from(value: u32) -> Self {
        match value {
            gl::NO_ERROR => GlErrors::NoError,
            gl::INVALID_ENUM => GlErrors::InvalidEnum,
            gl::INVALID_VALUE => GlErrors::InvalidValue,
            gl::INVALID_OPERATION => GlErrors::InvalidOperation,
            gl::INVALID_FRAMEBUFFER_OPERATION => GlErrors::InvalidFramebufferOperation,
            gl::OUT_OF_MEMORY => GlErrors::OutOfMemory,
            _ => GlErrors::Unknown(value)
        }
    }
}

pub fn get_errors(gl: &gl::Gl) -> Vec<GlErrors> {
    let mut errors = Vec::new();

    unsafe {
        loop {
            let error = gl.GetError();
            if error == gl::NO_ERROR {
                break;
            }
            errors.push(error.into());
        }
    }

    errors
}

#[derive(Error, Debug)]
pub enum BufferError {
    #[error("Failed to create OpenGL buffer")]
    Creation,
    #[error("Failed to bind OpenGL buffer {id}: {reason}")]
    Binding {
        id: u32,
        reason: String
    },
    #[error("Failed to set OpenGL buffer data for {id}: {reason}")]
    SetData {
        id: u32,
        reason: String
    },
    #[error("Failed to define OpenGL buffer attribute pointer for {id}: {reason}")]
    DefineAttribPointer {
        id: u32,
        reason: String
    },
}

pub struct VertexArray {
    gl: gl::Gl,
    id: u32,
    pub vbo: Buffer,
    pub ebo: Option<Buffer>
}

impl VertexArray {
    pub fn new(gl: gl::Gl, create_ebo: bool) -> Result<Self, BufferError> {
        let mut id: u32 = 0;

        // SAFETY: n is positive
        unsafe {
            gl.GenVertexArrays(1, &mut id);
            if id == 0 || !get_errors(&gl).is_empty() {
                return Err(BufferError::Creation);
            }
        }

        let vbo = Buffer::new(gl.clone())?;
        let ebo = if create_ebo { Some(Buffer::new(gl.clone())?) } else { None };

        Ok(Self {
            gl,
            id,
            vbo,
            ebo
        })
    }

    fn bind_internal(&self, id: u32) -> Result<(), BufferError> {
        // SAFETY: self.id is generated in new and *should* be good
        //         GL_INVALID_OPERATION is caught
        unsafe {
            self.gl.BindVertexArray(id);
            let errors = get_errors(&self.gl);
            if !errors.is_empty() && errors.contains(&GlErrors::InvalidOperation) {
                return Err(BufferError::Binding {
                    id,
                    reason: "Array is not zero or previously created by glGenVertexArrays".to_string()
                });
            }
        }
        Ok(())
    }

    pub fn bind(&self) -> Result<(), BufferError> {
        self.bind_internal(self.id)
    }

    pub fn unbind(&self) -> Result<(), BufferError> {
        self.bind_internal(0)
    }
}

impl Drop for VertexArray {
    fn drop(&mut self) {
        // SAFETY: self.id is generated in new and *should* be good
        //         n is positive
        unsafe {
            self.gl.DeleteVertexArrays(1, &self.id);
            get_errors(&self.gl); // TODO: maybe check for GL_INVALID_VALUE?
        }
    }
}

pub struct Buffer {
    gl: gl::Gl,
    id: u32,
    bound_target: Option<gl::types::GLenum>
}

impl Buffer {
    pub fn new(gl: gl::Gl) -> Result<Self, BufferError> {
        let mut id: u32 = 0;
        // SAFETY: n is positive
        unsafe {
            gl.GenBuffers(1, &mut id);
            if id == 0 || !get_errors(&gl).is_empty() {
                return Err(BufferError::Creation);
            }
        }

        Ok(Self {
            gl,
            id,
            bound_target: None,
        })
    }

    fn bind_internal(&mut self, target: gl::types::GLenum, id: u32) -> Result<(), BufferError> {
        // SAFETY: id is generated in new and *should* be good or is zero
        //         GL_INVALID_ENUM is caught
        //         GL_INVALID_VALUE is caught
        unsafe {
            self.gl.BindBuffer(target, id);
            let errors = get_errors(&self.gl);
            if !errors.is_empty() {
                if errors.contains(&GlErrors::InvalidEnum) {
                    return Err(BufferError::Binding {
                        id,
                        reason: format!("Invalid target: {}", target)
                    })
                }
                if errors.contains(&GlErrors::InvalidValue) {
                    return Err(BufferError::Binding {
                        id,
                        reason: format!("Buffer ID {} was not returned from glGenBuffers or zero", id)
                    })
                }
            }
        }
        Ok(())
    }

    pub fn bind(&mut self, target: gl::types::GLenum) -> Result<(), BufferError> {
        if self.bound_target.is_some_and(|t| t != target) {
            self.unbind()?;
        }

        self.bind_internal(target, self.id)?;
        self.bound_target = Some(target);

        Ok(())
    }

    pub fn unbind(&mut self) -> Result<(), BufferError> {
        if let Some(target) = self.bound_target {
            self.bind_internal(target, 0)?;
            self.bound_target = None;
        }

        Ok(())
    }

    pub fn set_data<T>(&mut self, usage: gl::types::GLenum, data: &[T]) -> Result<(), BufferError> {
        if let Some(target) = self.bound_target {
            // SAFETY: self.bound_target is set in bind and is valid
            //         GL_INVALID_ENUM is caught
            //         GL_INVALID_VALUE is caught
            //         GL_INVALID_OPERATION is caught
            //         GL_OUT_OF_MEMORY is caught
            unsafe {
                self.gl.BufferData(
                    target,
                    size_of_val(data) as gl::types::GLsizeiptr,
                    data.as_ptr() as *const c_void,
                    usage
                );

                let errors = get_errors(&self.gl);
                if !errors.is_empty() {
                    if errors.contains(&GlErrors::InvalidEnum) {
                        return Err(BufferError::SetData {
                            id: self.id,
                            reason: format!("Invalid target or usage: {}, {}", target, usage)
                        })
                    }
                    if errors.contains(&GlErrors::InvalidValue) {
                        return Err(BufferError::SetData {
                            id: self.id,
                            reason: format!("Size is negative: {}", size_of_val(data))
                        })
                    }
                    if errors.contains(&GlErrors::InvalidOperation) {
                        return Err(BufferError::SetData {
                            id: self.id,
                            reason: "Bound buffer is 0 or buffer is immutable".to_string()
                        })
                    }
                    if errors.contains(&GlErrors::OutOfMemory) {
                        return Err(BufferError::SetData {
                            id: self.id,
                            reason: format!("Unable to create a buffer with size {}", size_of_val(data))
                        })
                    }
                }
            }
        } else {
            return Err(BufferError::SetData {
                id: self.id,
                reason: "Buffer is not bound to any target".to_string()
            });
        }

        Ok(())
    }

    pub fn define_attrib_pointer<T: GlType>(&mut self, index: u32, size: i32, stride: i32, offset: i32) -> Result<(), BufferError> {
        if self.bound_target.is_none_or(|t| t != gl::ARRAY_BUFFER) {
            return Err(BufferError::DefineAttribPointer {
                id: self.id,
                reason: "Buffer is not bound to GL_ARRAY_BUFFER".to_string()
            });
        }

        if !(1..=4).contains(&size) {
            return Err(BufferError::DefineAttribPointer {
                id: self.id,
                reason: format!("Invalid size (size must be 1, 2, 3, 4, GL_BGRA): {}", size)
            });
        }

        // SAFETY: index is less than GL_MAX_VERTEX_ATTRIBS, size is 1, 2, 3, 4, GL_BGRA, or stride is positive
        //         GL_ARRAY_BUFFER is bound to a non-zero buffer
        //         GL_INVALID_ENUM is caught
        //         GL_INVALID_VALUE is caught
        //         GL_INVALID_OPERATION is caught
        unsafe {
            self.gl.VertexAttribPointer(
                index,
                size,
                T::GL_TYPE,
                gl::FALSE,
                stride * size_of::<T>() as i32,
                (offset * size_of::<T>() as i32) as *const c_void
            );
            let errors = get_errors(&self.gl);
            if !errors.is_empty() {
                if errors.contains(&GlErrors::InvalidValue) {
                    return Err(BufferError::DefineAttribPointer {
                        id: self.id,
                        reason: format!("Index is greater than GL_MAX_VERTEX_ATTRIBS, size is not 1, 2, 3, 4, GL_BGRA, or stride is negative: index={}, size={}, stride={}", index, size, stride)
                    })
                }
                if errors.contains(&GlErrors::InvalidEnum) {
                    return Err(BufferError::DefineAttribPointer {
                        id: self.id,
                        reason: format!("Invalid type: {}", T::GL_TYPE)
                    })
                }
                if errors.contains(&GlErrors::InvalidOperation) {
                    if size == gl::BGRA as i32 {
                        return Err(BufferError::DefineAttribPointer {
                            id: self.id,
                            reason: format!("Type is not GL_UNSIGNED_BYTE, GL_INT_2_10_10_10_REV, or GL_UNSIGNED_INT_2_10_10_10_REV: {}", T::GL_TYPE)
                        })
                    }
                    if T::GL_TYPE == gl::INT_2_10_10_10_REV || T::GL_TYPE == gl::UNSIGNED_INT_2_10_10_10_REV {
                        return Err(BufferError::DefineAttribPointer {
                            id: self.id,
                            reason: format!("Type is GL_INT_2_10_10_10_REV or GL_UNSIGNED_INT_2_10_10_10_REV, but size is not 4 or GL_BGRA: {}", size)
                        })
                    }
                    if T::GL_TYPE == gl::UNSIGNED_INT_10F_11F_11F_REV {
                        return Err(BufferError::DefineAttribPointer {
                            id: self.id,
                            reason: format!("Type is GL_UNSIGNED_INT_10F_11F_11F_REV, but size is not 3: {}", size)
                        })
                    }
                    return Err(BufferError::DefineAttribPointer {
                        id: self.id,
                        reason: "GL_ARRAY_BUFFER buffer is bound to 0".to_string()
                    })
                }
            }

            self.gl.EnableVertexAttribArray(index);
            let errors = get_errors(&self.gl);
            if !errors.is_empty() {
                if errors.contains(&GlErrors::InvalidOperation) {
                    return Err(BufferError::DefineAttribPointer {
                        id: self.id,
                        reason: "GL_ARRAY_BUFFER buffer is bound to 0".to_string()
                    })
                }
                if errors.contains(&GlErrors::InvalidValue) {
                    return Err(BufferError::DefineAttribPointer {
                        id: self.id,
                        reason: format!("Index is greater than GL_MAX_VERTEX_ATTRIBS: {}", index)
                    })
                }
            }
        }

        Ok(())
    }
}

impl Drop for Buffer {
    fn drop(&mut self) {
        unsafe {
            self.gl.DeleteBuffers(1, &self.id);
        }
    }
}
