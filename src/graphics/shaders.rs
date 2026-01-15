use std::collections::HashMap;
use std::ffi::CString;
use nalgebra::Vector4;
use crate::gl;
use thiserror::Error;

#[derive(Error, Debug)]
pub enum ShaderError {
    #[error("Shader program creation failed")]
    ShaderProgramCreationFailed,

    #[error("Shader creation failed")]
    ShaderCreationFailed,

    #[error("Shader compilation failed: {0}")]
    ShaderCompilationFailed(String),

    #[error("Shader linking failed: {0}")]
    ShaderLinkingFailed(String),
    #[error("Shader program already linked")]
    ShaderProgramAlreadyLinked,
    #[error("Shader program not linked")]
    ShaderProgramNotLinked,

    #[error("Shader uniform not found: {0}")]
    ShaderUniformNotFound(String),
}

pub struct ShaderProgram {
    gl: gl::Gl,
    program: u32,
    uniform_locations: HashMap<String, i32>,
}

impl ShaderProgram {
    pub fn new(gl: gl::Gl, vertex_shader_source: &str, fragment_shader_source: &str) -> Result<Self, ShaderError> {
        let shader_program: u32 = unsafe {
            gl.CreateProgram()
        };
        if shader_program == 0 {
            return Err(ShaderError::ShaderProgramCreationFailed);
        }

        let mut this = ShaderProgram {
            gl,
            program: shader_program,
            uniform_locations: HashMap::new(),
        };

        let vertex_shader = this.attach_shader(vertex_shader_source, gl::VERTEX_SHADER)?;
        let fragment_shader = this.attach_shader(fragment_shader_source, gl::FRAGMENT_SHADER)?;
        this.link(vec![vertex_shader, fragment_shader])?;

        Ok(this)
    }

    fn attach_shader(&mut self, shader_source: &str, shader_type: gl::types::GLenum) -> Result<u32, ShaderError> {
        let shader: u32 = unsafe {
            let shader: u32 = self.gl.CreateShader(shader_type);
            if shader == 0 {
                return Err(ShaderError::ShaderCreationFailed);
            }

            self.gl.ShaderSource(shader, 1, &(shader_source.as_bytes().as_ptr().cast()), &(shader_source.len() as i32));
            self.gl.CompileShader(shader);
            let mut shader_success: i32 = 0;
            self.gl.GetShaderiv(shader, gl::COMPILE_STATUS, &mut shader_success);
            if shader_success == 0 {
                let mut vec: Vec<u8> = Vec::with_capacity(512);
                let mut log_length: i32 = 0;
                self.gl.GetShaderInfoLog(shader, 512, &mut log_length, vec.as_mut_ptr().cast());
                vec.set_len(log_length as usize);
                return Err(ShaderError::ShaderCompilationFailed(String::from_utf8_lossy(&vec).to_string()));
            }
            shader
        };

        unsafe {
            self.gl.AttachShader(self.program, shader);
        };

        Ok(shader)
    }

    fn link(&mut self, shaders: Vec<u32>) -> Result<(), ShaderError> {
        unsafe {
            self.gl.LinkProgram(self.program);
            let mut program_success: i32 = 0;
            self.gl.GetProgramiv(self.program, gl::LINK_STATUS, &mut program_success);
            if program_success == 0 {
                let mut vec: Vec<u8> = Vec::with_capacity(512);
                let mut log_length: i32 = 0;
                self.gl.GetProgramInfoLog(self.program, 512, &mut log_length, vec.as_mut_ptr().cast());
                vec.set_len(log_length as usize);
                return Err(ShaderError::ShaderLinkingFailed(String::from_utf8_lossy(&vec).to_string()));
            }

            for shader in shaders.iter() {
                self.gl.DetachShader(self.program, *shader);
            }
        }

        Ok(())
    }

    pub fn gl_use(&self) {
        unsafe {
            self.gl.UseProgram(self.program);
        }
    }

    fn get_uniform_location(&mut self, uniform: &str) -> Result<i32, ShaderError> {
        if let Some(location) = self.uniform_locations.get(uniform) {
            Ok(*location)
        } else {
            let uniform_str = CString::new(uniform).map_err(|_| ShaderError::ShaderUniformNotFound(uniform.to_string()))?;
            let location = unsafe { self.gl.GetUniformLocation(self.program, uniform_str.as_ptr()) };
            if location == -1 {
                return Err(ShaderError::ShaderUniformNotFound(uniform.to_string()));
            }
            self.uniform_locations.insert(uniform.to_string(), location);
            Ok(location)
        }
    }

    pub fn set_vector4f_uniform(&mut self, uniform: &str, value: &Vector4<f32>) -> Result<(), ShaderError> {
        let location = self.get_uniform_location(uniform)?;
        unsafe { self.gl.Uniform4fv(location, 1, value.as_ptr()) };
        Ok(())
    }

    pub fn set_matrix4f_uniform(&mut self, uniform: &str, value: &nalgebra::Matrix4<f32>) -> Result<(), ShaderError> {
        let location = self.get_uniform_location(uniform)?;
        unsafe { self.gl.UniformMatrix4fv(location, 1, gl::FALSE, value.as_ptr()) };
        Ok(())
    }
}
