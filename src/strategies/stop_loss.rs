use anyhow::Result;

pub struct StopLoss {
    fixed_stop_price: f64,
    trailing_stop_percent: f64,
    peak_price: f64,
}

impl StopLoss {
    pub fn new(entry_price: f64, fixed_stop_percent: f64, trailing_stop_percent: f64) -> Self {
        StopLoss {
            fixed_stop_price: entry_price * (1.0 - fixed_stop_percent),
            trailing_stop_percent,
            peak_price: entry_price,
        }
    }

    /// Checks if the stop-loss is triggered and updates the peak price for trailing stop-loss.
    pub fn check(&mut self, current_price: f64) -> bool {
        // Update peak price
        if current_price > self.peak_price {
            self.peak_price = current_price;
        }

        // Calculate trailing stop price based on the current peak
        let trailing_stop_price = self.peak_price * (1.0 - self.trailing_stop_percent);

        // Check if either stop-loss is triggered
        if current_price <= self.fixed_stop_price || current_price <= trailing_stop_price {
            return true;
        }

        false
    }
}