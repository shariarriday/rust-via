/** Thrown when a VIA definition JSON is malformed or unsupported. */
export class DefinitionError extends Error {
  constructor(message: string) {
    super(message);
    this.name = 'DefinitionError';
  }
}
