// Port of KiCad 10.0.8 thirdparty/lemon/lempar.c.

pub const YYSTACKDEPTH: usize = 100;

pub struct Tables {
    pub action: &'static [u8],
    pub lookahead: &'static [u8],
    pub shift_ofst: &'static [u8],
    pub reduce_ofst: &'static [i8],
    pub default: &'static [u8],
    pub rule_lhs: &'static [u8],
    pub rule_nrhs: &'static [i8],
    pub max_shift: u8,
    pub min_shiftreduce: u8,
    pub max_shiftreduce: u8,
    pub accept_action: u8,
    pub min_reduce: u8,
}

pub trait Grammar {
    type Minor: Default;
    const TABLES: Tables;
    fn reduce(&mut self, rule: usize, rhs: &mut [Self::Minor]) -> Self::Minor;
    fn syntax_error(&mut self);
    fn parse_failed(&mut self) {}
    fn accept(&mut self) {}
}

pub struct Parser<M> {
    states: Vec<(u8, u8)>,
    minors: Vec<M>,
    errcnt: i32,
}

impl<M: Default> Default for Parser<M> {
    fn default() -> Parser<M> {
        let mut states = Vec::with_capacity(YYSTACKDEPTH);
        let mut minors = Vec::with_capacity(YYSTACKDEPTH);
        states.push((0, 0));
        minors.push(M::default());
        Parser { states, minors, errcnt: -1 }
    }
}

fn find_shift_action(tables: &Tables, lookahead: u8, stateno: u8) -> u8 {
    if stateno > tables.max_shift {
        return stateno;
    }
    let i = usize::from(tables.shift_ofst[usize::from(stateno)]) + usize::from(lookahead);
    if tables.lookahead[i] != lookahead { tables.default[usize::from(stateno)] } else { tables.action[i] }
}

fn find_reduce_action(tables: &Tables, stateno: u8, lookahead: u8) -> u8 {
    let i = isize::from(tables.reduce_ofst[usize::from(stateno)]) + isize::from(lookahead);
    tables.action[i as usize]
}

impl<M: Default> Parser<M> {
    fn top(&self) -> usize {
        self.states.len() - 1
    }

    fn pop_all(&mut self) {
        self.states.truncate(1);
        self.minors.truncate(1);
    }

    fn shift(&mut self, tables: &Tables, new_state: u8, major: u8, minor: M) {
        if self.top() + 1 > YYSTACKDEPTH - 1 {
            self.pop_all();
            return;
        }
        let stateno = if new_state > tables.max_shift { new_state + tables.min_reduce - tables.min_shiftreduce } else { new_state };
        self.states.push((stateno, major));
        self.minors.push(minor);
    }

    fn reduce<G: Grammar<Minor = M>>(&mut self, grammar: &mut G, rule: usize) -> u8 {
        let tables = &G::TABLES;
        let size = usize::from(tables.rule_nrhs[rule].unsigned_abs());
        let base = self.states.len() - size;
        let lhs = grammar.reduce(rule, &mut self.minors[base..]);
        let goto = tables.rule_lhs[rule];
        let act = find_reduce_action(tables, self.states[base - 1].0, goto);
        self.states.truncate(base);
        self.minors.truncate(base);
        self.states.push((act, goto));
        self.minors.push(lhs);
        act
    }

    pub fn parse<G: Grammar<Minor = M>>(&mut self, grammar: &mut G, major: u8, minor: M) {
        let tables = &G::TABLES;
        let end_of_input = major == 0;
        let mut minor = Some(minor);
        let mut act = self.states[self.top()].0;
        loop {
            act = find_shift_action(tables, major, act);
            if act >= tables.min_reduce {
                let rule = usize::from(act - tables.min_reduce);
                if tables.rule_nrhs[rule] == 0 && self.top() >= YYSTACKDEPTH - 1 {
                    self.pop_all();
                    break;
                }
                act = self.reduce(grammar, rule);
            } else if act <= tables.max_shiftreduce {
                self.shift(tables, act, major, minor.take().unwrap_or_default());
                self.errcnt -= 1;
                break;
            } else if act == tables.accept_action {
                self.states.pop();
                self.minors.pop();
                self.errcnt = -1;
                grammar.accept();
                return;
            } else {
                if self.errcnt <= 0 {
                    grammar.syntax_error();
                }
                self.errcnt = 3;
                if end_of_input {
                    self.pop_all();
                    grammar.parse_failed();
                    self.errcnt = -1;
                }
                break;
            }
        }
    }
}
