/** Texto de um erro vindo do núcleo, de uma promessa rejeitada ou de qualquer valor lançado. */
export function errorMessage(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}
