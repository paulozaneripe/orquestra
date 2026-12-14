import type { NotificationSoundId } from '../config/notifications';

/** Uma nota do som: começa em `start` (segundos), soa por `duration` e some aos poucos. */
interface Tone {
  frequency: number;
  /** Frequência ao fim da nota, para os sons que deslizam (bolha, gota). */
  endFrequency?: number;
  start: number;
  duration: number;
  wave: OscillatorType;
  volume: number;
}

/** Sino: parciais inarmônicas de um sino pequeno (proporções clássicas) sobre a nota base. */
const bell = (base: number, start: number): Tone[] =>
  [
    { ratio: 1, volume: 0.22, duration: 1.4 },
    { ratio: 2, volume: 0.1, duration: 1 },
    { ratio: 2.76, volume: 0.07, duration: 0.8 },
    { ratio: 5.4, volume: 0.035, duration: 0.45 },
  ].map(({ ratio, volume, duration }) => ({ frequency: base * ratio, start, duration, wave: 'sine', volume }));

/** Madeira: nota curta de marimba (base mais o brilho do quarto harmônico, que some logo). */
const marimba = (base: number, start: number): Tone[] => [
  { frequency: base, start, duration: 0.32, wave: 'sine', volume: 0.3 },
  { frequency: base * 4, start, duration: 0.06, wave: 'sine', volume: 0.08 },
];

/** Sons originais do Orquestra, sintetizados na hora: nenhum arquivo de áudio de terceiros. */
const SOUND_TONES: Record<Exclude<NotificationSoundId, 'none'>, Tone[]> = {
  bolha: [
    { frequency: 520, endFrequency: 880, start: 0, duration: 0.09, wave: 'sine', volume: 0.28 },
    { frequency: 760, endFrequency: 1320, start: 0.1, duration: 0.11, wave: 'sine', volume: 0.24 },
  ],
  cristal: [
    { frequency: 1318.5, start: 0, duration: 0.45, wave: 'triangle', volume: 0.16 },
    { frequency: 1661.2, start: 0.08, duration: 0.45, wave: 'triangle', volume: 0.14 },
    { frequency: 1975.5, start: 0.16, duration: 0.7, wave: 'triangle', volume: 0.13 },
  ],
  gota: [
    { frequency: 1500, endFrequency: 520, start: 0, duration: 0.14, wave: 'sine', volume: 0.3 },
    { frequency: 980, endFrequency: 640, start: 0.17, duration: 0.1, wave: 'sine', volume: 0.12 },
  ],
  madeira: [...marimba(523.25, 0), ...marimba(392, 0.15)],
  sino: bell(880, 0),
};

let context: AudioContext | null = null;

/** Toca o som escolhido; "Nenhum" não toca nada. */
export function playNotificationSound(soundId: NotificationSoundId): void {
  if (soundId === 'none') return;
  context ??= new AudioContext();
  const audio = context;
  if (audio.state === 'suspended') void audio.resume();
  const now = audio.currentTime + 0.02;
  for (const tone of SOUND_TONES[soundId]) {
    const start = now + tone.start;
    const end = start + tone.duration;
    const oscillator = audio.createOscillator();
    const gain = audio.createGain();
    oscillator.type = tone.wave;
    oscillator.frequency.setValueAtTime(tone.frequency, start);
    if (tone.endFrequency) oscillator.frequency.exponentialRampToValueAtTime(tone.endFrequency, end);
    gain.gain.setValueAtTime(0.0001, start);
    gain.gain.linearRampToValueAtTime(tone.volume, start + 0.006);
    gain.gain.exponentialRampToValueAtTime(0.0001, end);
    oscillator.connect(gain).connect(audio.destination);
    oscillator.start(start);
    oscillator.stop(end + 0.02);
  }
}
