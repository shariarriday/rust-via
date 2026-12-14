/**
 * Safe evaluator for VIA `showIf` expressions such as
 * `{id_qmk_rgb_matrix_effect} != 0 && {id_qmk_rgb_matrix_effect} != 24`.
 *
 * Grammar (lowest to highest precedence):
 *   or      := and ('||' and)*
 *   and     := equal ('&&' equal)*
 *   equal   := compare (('==' | '!=') compare)*
 *   compare := unary (('<' | '<=' | '>' | '>=') unary)*
 *   unary   := '!' unary | primary
 *   primary := number | '{' identifier '}' | '(' or ')'
 *
 * Nothing is ever passed to `eval`.
 */

export type ValueLookup = (id: string) => number;
type Node = (lookup: ValueLookup) => number;

export class ShowIfError extends Error {
  constructor(message: string) {
    super(message);
    this.name = 'ShowIfError';
  }
}

type Token =
  | { readonly kind: 'number'; readonly value: number }
  | { readonly kind: 'id'; readonly value: string }
  | { readonly kind: 'op'; readonly value: string };

const OPERATORS = ['===', '!==', '&&', '||', '==', '!=', '<=', '>=', '<', '>', '!', '(', ')'];

function tokenize(source: string): Token[] {
  const tokens: Token[] = [];
  let i = 0;
  while (i < source.length) {
    const ch = source[i]!;
    if (/\s/.test(ch)) {
      i++;
      continue;
    }
    if (ch === '{') {
      const end = source.indexOf('}', i);
      if (end < 0) throw new ShowIfError(`Unclosed "{" in "${source}".`);
      const id = source.slice(i + 1, end).trim();
      if (!/^[A-Za-z_]\w*$/.test(id)) throw new ShowIfError(`Invalid identifier "${id}".`);
      tokens.push({ kind: 'id', value: id });
      i = end + 1;
      continue;
    }
    const numberMatch = /^(0x[0-9a-f]+|\d+)/i.exec(source.slice(i));
    if (numberMatch?.[1]) {
      tokens.push({ kind: 'number', value: Number(numberMatch[1]) });
      i += numberMatch[1].length;
      continue;
    }
    const op = OPERATORS.find((candidate) => source.startsWith(candidate, i));
    if (!op) throw new ShowIfError(`Unexpected "${ch}" in "${source}".`);
    tokens.push({ kind: 'op', value: op });
    i += op.length;
  }
  return tokens;
}

class Parser {
  private position = 0;

  constructor(
    private readonly tokens: readonly Token[],
    private readonly source: string,
  ) {}

  parse(): Node {
    if (this.tokens.length === 0) throw new ShowIfError('Empty expression.');
    const node = this.or();
    if (this.position < this.tokens.length) {
      throw new ShowIfError(`Unexpected trailing input in "${this.source}".`);
    }
    return node;
  }

  private peekOp(...ops: string[]): string | null {
    const token = this.tokens[this.position];
    return token?.kind === 'op' && ops.includes(token.value) ? token.value : null;
  }

  private or(): Node {
    let left = this.and();
    while (this.peekOp('||')) {
      this.position++;
      const lhs = left;
      const rhs = this.and();
      left = (lookup) => (lhs(lookup) || rhs(lookup) ? 1 : 0);
    }
    return left;
  }

  private and(): Node {
    let left = this.equality();
    while (this.peekOp('&&')) {
      this.position++;
      const lhs = left;
      const rhs = this.equality();
      left = (lookup) => (lhs(lookup) && rhs(lookup) ? 1 : 0);
    }
    return left;
  }

  private equality(): Node {
    let left = this.comparison();
    let op: string | null;
    while ((op = this.peekOp('==', '===', '!=', '!=='))) {
      this.position++;
      const lhs = left;
      const rhs = this.comparison();
      const equal = op === '==' || op === '===';
      left = (lookup) => ((lhs(lookup) === rhs(lookup)) === equal ? 1 : 0);
    }
    return left;
  }

  private comparison(): Node {
    let left = this.unary();
    let op: string | null;
    while ((op = this.peekOp('<', '<=', '>', '>='))) {
      this.position++;
      const lhs = left;
      const rhs = this.unary();
      const compare = op;
      left = (lookup) => {
        const a = lhs(lookup);
        const b = rhs(lookup);
        const result =
          compare === '<' ? a < b : compare === '<=' ? a <= b : compare === '>' ? a > b : a >= b;
        return result ? 1 : 0;
      };
    }
    return left;
  }

  private unary(): Node {
    if (this.peekOp('!')) {
      this.position++;
      const operand = this.unary();
      return (lookup) => (operand(lookup) ? 0 : 1);
    }
    return this.primary();
  }

  private primary(): Node {
    const token = this.tokens[this.position++];
    if (!token) throw new ShowIfError(`Unexpected end of "${this.source}".`);
    if (token.kind === 'number') {
      const value = token.value;
      return () => value;
    }
    if (token.kind === 'id') {
      const id = token.value;
      return (lookup) => lookup(id);
    }
    if (token.value === '(') {
      const inner = this.or();
      if (!this.peekOp(')')) throw new ShowIfError(`Missing ")" in "${this.source}".`);
      this.position++;
      return inner;
    }
    throw new ShowIfError(`Unexpected "${token.value}" in "${this.source}".`);
  }
}

const cache = new Map<string, Node>();

/** Parses an expression, throwing {@link ShowIfError} if it is invalid. */
export function compileShowIf(expression: string): (lookup: ValueLookup) => boolean {
  let node = cache.get(expression);
  if (!node) {
    node = new Parser(tokenize(expression), expression).parse();
    cache.set(expression, node);
  }
  const compiled = node;
  return (lookup) => compiled(lookup) !== 0;
}

/** Evaluates an expression; unknown ids evaluate to 0. */
export function evaluateShowIf(expression: string, lookup: ValueLookup): boolean {
  return compileShowIf(expression)(lookup);
}
