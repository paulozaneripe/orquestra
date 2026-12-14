import { app } from './app';
import { chat } from './chat';
import { common } from './common';
import { panels } from './panels';
import { richContent } from './richContent';
import { runs } from './runs';
import { settings } from './settings';

/** Dicionário de referência: o inglês precisa ter exatamente a mesma forma (o TypeScript confere). */
export const ptBR = { common, app, chat, richContent, runs, panels, settings };

export type Messages = typeof ptBR;
