use quad64_core::{Quad64CoreError, Result};

pub(super) struct Output {
    data: Vec<u8>,
    size: usize,
    format: &'static str,
}

impl Output {
    pub fn new(size: usize, format: &'static str) -> Self {
        Self {
            data: Vec::with_capacity(size),
            size,
            format,
        }
    }

    pub fn is_full(&self) -> bool {
        self.data.len() >= self.size
    }

    fn reserve(&self, len: usize) -> Result<()> {
        if len > self.size - self.data.len() {
            return Err(Quad64CoreError::InvalidData(format!(
                "{} block unpacks to more than {} bytes",
                self.format, self.size
            )));
        }
        Ok(())
    }

    pub fn literals(&mut self, bytes: &[u8]) -> Result<()> {
        self.reserve(bytes.len())?;
        self.data.extend_from_slice(bytes);
        Ok(())
    }

    pub fn repeat(&mut self, distance: usize, len: usize) -> Result<()> {
        self.reserve(len)?;
        let from = self.data.len().checked_sub(distance).ok_or_else(|| {
            Quad64CoreError::InvalidData(format!(
                "{} match distance {distance} exceeds {} written bytes",
                self.format,
                self.data.len()
            ))
        })?;
        for i in from..from + len {
            self.data.push(self.data[i]);
        }
        Ok(())
    }

    pub fn finish(self) -> Result<Vec<u8>> {
        if !self.is_full() {
            return Err(Quad64CoreError::InvalidData(format!(
                "{} block unpacks to {} bytes instead of {}",
                self.format,
                self.data.len(),
                self.size
            )));
        }
        Ok(self.data)
    }
}
