import { create } from 'zustand';

import { coreClient } from '../core/coreClient';
import type { ConnectionCheck, IntegrationKind, SaveGitProfileParams, SetupStatus, SetupStep } from '../core/types';

interface SetupState {
  /** Estado vindo do núcleo (fonte da verdade); `null` até a primeira leitura. */
  status: SetupStatus | null;
  /** Mantém o passo a passo aberto depois de concluído (revisão ou tela final). */
  isReviewing: boolean;
  /** Somente no modo de captura de telas: etapa exibida e liberação do app sem configuração real. */
  capturePreviewStep: SetupStep | null;
  captureBypass: boolean;
  load: () => Promise<void>;
  apply: (status: SetupStatus) => void;
  /** Grava o nome e a cor do avatar; devolve o estado novo (para seguir à próxima etapa pendente). */
  saveUserProfile: (name: string, avatarColor: string) => Promise<SetupStatus>;
  saveGitProfile: (params: SaveGitProfileParams) => Promise<void>;
  finishRepositoriesStep: () => Promise<void>;
  connectIntegration: (kind: IntegrationKind, baseUrl: string, token: string) => Promise<void>;
  /** Testa a conexão do provedor (CLI logada e um pedido real e curto); passando, o LLM conta como conectado. */
  /** Confere de novo, no serviço, o token salvo da integração. */
  testIntegration: (kind: IntegrationKind) => Promise<ConnectionCheck>;
  /** Remove um host de código (com a identidade git dele) enquanto o outro continua conectado. */
  removeIntegration: (kind: IntegrationKind) => Promise<void>;
  testProvider: (providerId: string) => Promise<ConnectionCheck>;
  /** Abre o login da CLI no navegador, espera a pessoa entrar e testa a conexão (`null` = login cancelado). */
  signInProvider: (providerId: string) => Promise<ConnectionCheck | null>;
  /** Encerra o login aberto no navegador (o signInProvider pendente termina sem mudar nada). */
  cancelSignIn: (providerId: string) => Promise<void>;
  startReview: () => void;
  finishReview: () => void;
  previewForCapture: (step: SetupStep | 'skip') => void;
}

export const useSetupStore = create<SetupState>()((set, get) => ({
  status: null,
  isReviewing: false,
  capturePreviewStep: null,
  captureBypass: false,
  load: async () => get().apply(await coreClient.setupStatus()),
  apply: (status) => {
    // Ao concluir pela primeira vez, o passo a passo continua aberto para mostrar a tela final.
    const justCompleted = status.completed && get().status?.completed === false;
    set((state) => ({ status, isReviewing: state.isReviewing || justCompleted }));
  },
  saveUserProfile: async (name, avatarColor) => {
    const status = await coreClient.saveUserProfile(name, avatarColor);
    get().apply(status);
    return status;
  },
  saveGitProfile: async (params) => get().apply(await coreClient.saveGitProfile(params)),
  finishRepositoriesStep: async () => get().apply(await coreClient.finishRepositoriesStep()),
  connectIntegration: async (kind, baseUrl, token) => get().apply(await coreClient.connectIntegration(kind, baseUrl, token)),
  removeIntegration: async (kind) => get().apply(await coreClient.removeIntegration(kind)),
  testIntegration: async (kind) => {
    const check = await coreClient.testIntegration(kind);
    get().apply(check.setup);
    return check;
  },
  testProvider: async (providerId) => {
    const check = await coreClient.testProvider(providerId);
    get().apply(check.setup);
    return check;
  },
  signInProvider: async (providerId) => {
    const check = await coreClient.signInProvider(providerId);
    if (check) get().apply(check.setup);
    return check;
  },
  cancelSignIn: async (providerId) => get().apply(await coreClient.cancelSignIn(providerId)),
  startReview: () => set({ isReviewing: true }),
  finishReview: () => set({ isReviewing: false }),
  previewForCapture: (step) => set(step === 'skip' ? { captureBypass: true } : { capturePreviewStep: step }),
}));

/** O app só libera o chat depois do passo a passo concluído. */
export const selectShowSetup = (state: SetupState) =>
  state.status !== null && !state.captureBypass && (!state.status.completed || state.isReviewing);

/** O YouTrack está conectado: sem ele (é opcional) a aba Tarefa não aparece nas conversas. */
export const selectIsYoutrackConnected = (state: SetupState) =>
  state.status?.integrations.some((connection) => connection.kind === 'youtrack') ?? false;

/** Ordem das etapas; o núcleo decide qual é a atual (`currentStep`). */
export const SETUP_STEPS: SetupStep[] = ['profile', 'integrations', 'git', 'repositories', 'providers', 'done'];

/** Etapa já concluída segundo o núcleo (a atual e as seguintes ainda não). */
export const isSetupStepDone = (status: SetupStatus, step: SetupStep) =>
  SETUP_STEPS.indexOf(status.currentStep) > SETUP_STEPS.indexOf(step);
