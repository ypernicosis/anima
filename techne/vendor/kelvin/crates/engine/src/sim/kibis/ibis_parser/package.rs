// Port of KiCad 10.0.8 eeschema/sim/kibis/ibis_parser.cpp (the package model and matrix readers).

use super::*;

impl IbisParser<'_> {
    pub(super) fn read_package_model_pins(&mut self) -> bool {
        self.continue_ = IbisParserContinue::PackagemodelPins;
        if let Some(word) = self.read_word() {
            let package_model = &mut self.ibis_file.package_models[self.current_package_model.expect("a package model")];
            let index = package_model.pins.len() as i32;
            package_model.pins.insert(word, index);
        }
        true
    }

    pub(super) fn read_matrix_pin_index(&mut self) -> Option<i32> {
        let Some(word) = self.read_word() else {
            self.report("Missing pin name/number for matrix row.", Severity::Info);
            return None;
        };
        let package_model = &self.ibis_file.package_models[self.current_package_model.expect("a package model")];
        match package_model.pins.get(&word) {
            Some(&index) => Some(index),
            None => {
                self.report("Invalid pin name/number in matrix row.", Severity::Info);
                None
            }
        }
    }

    pub(super) fn matrix_mut(&mut self, (package_model, matrix): (usize, Matrix)) -> &mut IbisMatrix {
        let package_model = &mut self.ibis_file.package_models[package_model];
        match matrix {
            Matrix::Resistance => &mut package_model.resistance_matrix,
            Matrix::Capacitance => &mut package_model.capacitance_matrix,
            Matrix::Inductance => &mut package_model.inductance_matrix,
        }
    }

    pub(super) fn read_matrix_type(&mut self, matrix: Matrix) -> bool {
        let matrix = (self.current_package_model.expect("a package model"), matrix);
        self.current_matrix = Some(matrix);
        {
            let current = self.matrix_mut(matrix);
            current.matrix_type = IbisMatrixType::Undefined;
            current.rows = -1;
            current.cols = -1;
        }
        self.current_matrix_row = -1;
        self.current_matrix_col = -1;
        self.continue_ = IbisParserContinue::None;
        let Some(word) = self.read_word() else {
            self.report("The matrix type is missing.", Severity::Error);
            return false;
        };
        let matrix_type = if compare_ibis_word(&word, "Banded_matrix") {
            IbisMatrixType::Banded
        } else if compare_ibis_word(&word, "Full_matrix") {
            IbisMatrixType::Full
        } else if compare_ibis_word(&word, "Sparse_matrix") {
            IbisMatrixType::Sparse
        } else {
            self.report(&word, Severity::Warning);
            return false;
        };
        let num_pins = self.ibis_file.package_models[self.current_package_model.expect("a package model")].number_of_pins;
        let current = self.matrix_mut(matrix);
        current.matrix_type = matrix_type;
        if matrix_type != IbisMatrixType::Banded {
            current.rows = num_pins;
            current.cols = num_pins;
            current.data.resize((num_pins * num_pins).max(0) as usize, 0.0);
        }
        true
    }

    pub(super) fn read_matrix_bandwidth(&mut self) -> bool {
        let unexpected = match self.current_matrix {
            None => true,
            Some(matrix) => {
                let current = self.matrix_mut(matrix);
                current.matrix_type != IbisMatrixType::Banded || current.cols > 0
            }
        };
        if unexpected {
            self.report("Unexpected [Bandwidth] keyword.", Severity::Error);
            return false;
        }
        let mut bandwidth = 0;
        let status = self.read_int(&mut bandwidth);
        if status {
            if bandwidth < 0 {
                self.report("Matrix bandwidth must be >= 0.", Severity::Error);
                return false;
            }
            let num_pins = self.ibis_file.package_models[self.current_package_model.expect("a package model")].number_of_pins;
            let current = self.matrix_mut(self.current_matrix.expect("a matrix"));
            current.rows = num_pins;
            current.cols = 1 + bandwidth;
            current.data.resize((num_pins * (1 + bandwidth)).max(0) as usize, 0.0);
        }
        status
    }

    pub(super) fn read_matrix_row(&mut self) -> bool {
        let unexpected = match self.current_matrix {
            None => true,
            Some(matrix) => self.matrix_mut(matrix).rows < 0,
        };
        if unexpected {
            self.report("Unexpected [Row] keyword.", Severity::Error);
            return false;
        }
        let Some(index) = self.read_matrix_pin_index() else { return false };
        self.current_matrix_row = index;
        let full = self.matrix_mut(self.current_matrix.expect("a matrix")).matrix_type == IbisMatrixType::Full;
        self.current_matrix_col = if full { index } else { 0 };
        self.continue_ = IbisParserContinue::Matrix;
        true
    }

    pub(super) fn read_matrix_banded_or_full(&mut self) -> bool {
        let values = self.read_table_line();
        let matrix = self.current_matrix.expect("a matrix");
        for value in values {
            let cols = self.matrix_mut(matrix).cols;
            if self.current_matrix_col >= cols {
                self.report("Too much data for this matrix row.", Severity::Error);
                return false;
            }
            let index = self.current_matrix_row * cols + self.current_matrix_col;
            if index < 0 || index as usize >= self.matrix_mut(matrix).data.len() {
                self.report("Element location is outside the matrix.", Severity::Error);
                return false;
            }
            let mut element = self.matrix_mut(matrix).data[index as usize];
            let parsed = self.parse_double(&mut element, &value);
            self.matrix_mut(matrix).data[index as usize] = element;
            if !parsed {
                self.report("Failed to read a matrix element.", Severity::Error);
                return false;
            }
            self.current_matrix_col += 1;
        }
        true
    }

    pub(super) fn read_matrix_sparse(&mut self) -> bool {
        let Some(mut index) = self.read_matrix_pin_index() else {
            self.report("Failed to read a matrix pin name.", Severity::Error);
            return false;
        };
        let mut value = 0.0;
        if !self.read_double(&mut value) {
            self.report("Failed to read a matrix element.", Severity::Error);
            return false;
        }
        let matrix = self.current_matrix.expect("a matrix");
        index += self.current_matrix_row * self.matrix_mut(matrix).cols;
        if index < 0 || index as usize >= self.matrix_mut(matrix).data.len() {
            self.report("Element location is outside the matrix.", Severity::Error);
            return false;
        }
        self.matrix_mut(matrix).data[index as usize] = value;
        true
    }

    pub(super) fn read_matrix_data(&mut self) -> bool {
        let Some(matrix) = self.current_matrix else { return false };
        match self.matrix_mut(matrix).matrix_type {
            IbisMatrixType::Banded | IbisMatrixType::Full => self.read_matrix_banded_or_full(),
            IbisMatrixType::Sparse => self.read_matrix_sparse(),
            IbisMatrixType::Undefined => false,
        }
    }

    pub(super) fn parse_package_model_model_data(&mut self, keyword: &str) -> bool {
        if compare_ibis_word(keyword, "Resistance_Matrix") {
            self.read_matrix_type(Matrix::Resistance)
        } else if compare_ibis_word(keyword, "Capacitance_Matrix") {
            self.read_matrix_type(Matrix::Capacitance)
        } else if compare_ibis_word(keyword, "Inductance_Matrix") {
            self.read_matrix_type(Matrix::Inductance)
        } else if compare_ibis_word(keyword, "Bandwidth") {
            self.read_matrix_bandwidth()
        } else if compare_ibis_word(keyword, "Row") {
            self.read_matrix_row()
        } else if compare_ibis_word(keyword, "End_Model_Data") {
            self.context = IbisParserContext::Packagemodel;
            self.continue_ = IbisParserContinue::None;
            true
        } else {
            self.change_context(keyword)
        }
    }

    pub(super) fn parse_package_model(&mut self, keyword: &str) -> bool {
        let index = self.current_package_model.expect("a package model");
        if compare_ibis_word(keyword, "Manufacturer") {
            self.store_field(StringTarget::PackageModelManufacturer(index), false)
        } else if compare_ibis_word(keyword, "OEM") {
            self.store_field(StringTarget::PackageModelOem(index), false)
        } else if compare_ibis_word(keyword, "Description") {
            self.store_field(StringTarget::PackageModelDescription(index), false)
        } else if compare_ibis_word(keyword, "Number_of_Pins") {
            let mut pins = self.ibis_file.package_models[index].number_of_pins;
            let status = self.read_int(&mut pins);
            self.ibis_file.package_models[index].number_of_pins = pins;
            status
        } else if compare_ibis_word(keyword, "Pin_Numbers") {
            self.read_package_model_pins()
        } else if compare_ibis_word(keyword, "Model_Data") {
            self.context = IbisParserContext::PackagemodelModeldata;
            self.continue_ = IbisParserContinue::None;
            true
        } else {
            self.change_context(keyword)
        }
    }
}
