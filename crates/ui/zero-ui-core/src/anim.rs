/// Frame-rate independent cubic ease-out tween that settles automatically.
#[derive(Debug, Clone, Copy)]
pub struct Tween {
    current: f32,
    from: f32,
    to: f32,
    elapsed: f32,
    duration: f32,
}

impl Tween {
    pub fn new(initial: f32, duration_secs: f32) -> Self {
        Self {
            current: initial,
            from: initial,
            to: initial,
            elapsed: duration_secs.max(0.001),
            duration: duration_secs.max(0.001),
        }
    }

    pub fn set_target(&mut self, target: f32) {
        if (self.to - target).abs() > 0.0001 {
            self.from = self.current;
            self.to = target;
            self.elapsed = 0.0;
        }
    }

    pub fn snap(&mut self, value: f32) {
        self.current = value;
        self.from = value;
        self.to = value;
        self.elapsed = self.duration;
    }

    pub fn step(&mut self, dt_secs: f32) -> f32 {
        if self.is_settled() {
            self.current = self.to;
            return self.current;
        }
        self.elapsed = (self.elapsed + dt_secs.max(0.0)).min(self.duration);
        let t = (self.elapsed / self.duration).clamp(0.0, 1.0);
        let eased = 1.0 - (1.0 - t).powi(3);
        self.current = self.from + (self.to - self.from) * eased;
        if self.is_settled() {
            self.current = self.to;
        }
        self.current
    }

    #[inline]
    pub fn value(&self) -> f32 {
        self.current
    }

    #[inline]
    pub fn is_settled(&self) -> bool {
        self.elapsed >= self.duration || (self.to - self.current).abs() < 0.0005
    }
}

/// Numerical spring integrator with sub-stepping for smooth UI transitions.
#[derive(Debug, Clone, Copy)]
pub struct Spring {
    value: f32,
    target: f32,
    velocity: f32,
    stiffness: f32,
    damping: f32,
}

impl Spring {
    pub fn new(initial: f32, stiffness: f32, damping: f32) -> Self {
        Self {
            value: initial,
            target: initial,
            velocity: 0.0,
            stiffness: stiffness.max(1.0),
            damping: damping.max(0.1),
        }
    }

    pub fn snappy(initial: f32) -> Self {
        Self::new(initial, 320.0, 28.0)
    }

    pub fn set_target(&mut self, target: f32) {
        self.target = target;
    }

    pub fn snap(&mut self, value: f32) {
        self.value = value;
        self.target = value;
        self.velocity = 0.0;
    }

    pub fn step(&mut self, dt_secs: f32) -> f32 {
        if self.is_settled() {
            self.value = self.target;
            self.velocity = 0.0;
            return self.value;
        }
        let clamped_dt = dt_secs.clamp(0.0, 0.05);
        let sub_steps = ((clamped_dt / 0.008).ceil() as usize).max(1);
        let h = clamped_dt / sub_steps as f32;
        for _ in 0..sub_steps {
            let force = (self.target - self.value) * self.stiffness;
            let accel = force - self.velocity * self.damping;
            self.velocity += accel * h;
            self.value += self.velocity * h;
        }
        if self.is_settled() {
            self.value = self.target;
            self.velocity = 0.0;
        }
        self.value
    }

    #[inline]
    pub fn value(&self) -> f32 {
        self.value
    }

    #[inline]
    pub fn is_settled(&self) -> bool {
        (self.target - self.value).abs() < 0.001 && self.velocity.abs() < 0.001
    }
}

/// Clamps floating overlay coordinates `(x, y)` inside `(viewport_w, viewport_h)` with a 6px margin.
#[inline]
pub fn clamp_overlay_pos(
    x: f32,
    y: f32,
    popup_w: f32,
    popup_h: f32,
    viewport_w: f32,
    viewport_h: f32,
) -> (f32, f32) {
    let margin = 6.0;
    let max_x = (viewport_w - popup_w - margin).max(margin);
    let max_y = (viewport_h - popup_h - margin).max(margin);
    (x.clamp(margin, max_x), y.clamp(margin, max_y))
}
