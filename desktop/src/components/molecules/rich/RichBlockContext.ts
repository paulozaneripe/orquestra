import { createContext, useContext } from 'react';

export interface RichBlockContextValue {
  /** A mensagem ainda está chegando: blocos especiais ficam como código até o fim. */
  isStreaming: boolean;
  /** Perguntas só podem ser respondidas na última mensagem, com nada em andamento. */
  canAnswer: boolean;
  onAnswer: (content: string) => void;
}

export const RichBlockContext = createContext<RichBlockContextValue>({ isStreaming: false, canAnswer: false, onAnswer: () => {} });

export const useRichBlockContext = () => useContext(RichBlockContext);
