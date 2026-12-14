/** Caracteres de um texto como o núcleo conta (pontos de código: um emoji conta como um). */
export const countCharacters = (text: string) => [...text].length;

/** Corta o texto em `maxLength` caracteres, com reticências quando passou. */
export const truncate = (text: string, maxLength: number) => {
  const characters = [...text.trim()];
  return characters.length > maxLength ? `${characters.slice(0, maxLength - 1).join('')}…` : characters.join('');
};
