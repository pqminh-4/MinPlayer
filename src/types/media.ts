export type MediaType = 'audio' | 'video' | 'stream';

export interface AudioTrackInfo {
  index: number;
  streamIndex: number;
  codec: string;
  language?: string | null;
  title?: string | null;
  channels?: number | null;
}

export interface SubtitleTrackInfo {
  index: number;
  streamIndex: number;
  codec: string;
  language?: string | null;
  title?: string | null;
  externalPath?: string | null;
}

export interface MediaItem {
  id: string;
  filePath?: string | null;
  streamUrl?: string | null;
  mediaType: MediaType;
  title: string;
  artist?: string | null;
  album?: string | null;
  albumArtist?: string | null;
  genre?: string | null;
  year?: number | null;
  trackNumber?: number | null;
  discNumber?: number | null;
  seriesName?: string | null;
  seasonNumber?: number | null;
  episodeNumber?: number | null;
  durationMs: number;
  fileSize: number;
  bitrate?: number | null;
  sampleRate?: number | null;
  channels?: number | null;
  videoWidth?: number | null;
  videoHeight?: number | null;
  videoCodec?: string | null;
  videoPixFmt?: string | null;
  audioCodec?: string | null;
  container?: string | null;
  audioTracks: AudioTrackInfo[];
  subtitleTracks: SubtitleTrackInfo[];
  artworkPath?: string | null;
  dominantColor?: string | null;
  accentColor?: string | null;
  lyricsPath?: string | null;
  resumePositionMs: number;
  completed: boolean;
  playCount: number;
  isFavorite: boolean;
  lastPlayedAt?: number | null;
  addedAt: number;
  fileMtime?: number | null;
  needsTranscode?: boolean;
}

export interface LibraryFolder {
  id: string;
  path: string;
  kind: 'music' | 'video' | 'mixed';
  watchEnabled: boolean;
  lastScannedAt?: number | null;
}

export type SmartSortBy =
  | 'mostPlayed'
  | 'recentlyAdded'
  | 'recentlyPlayed'
  | 'titleAsc'
  | 'longest';

export interface SmartPlaylistRule {
  mediaType?: MediaType | null;
  favoritesOnly?: boolean;
  losslessOnly?: boolean;
  unfinishedOnly?: boolean;
  minPlayCount?: number | null;
  addedWithinDays?: number | null;
  genreContains?: string | null;
  artistContains?: string | null;
  sortBy: SmartSortBy;
  limit?: number | null;
}

export interface GlobalShortcutsConfig {
  playPause: string;
  next: string;
  prev: string;
  toggleMini: string;
}

export interface Playlist {
  id: string;
  name: string;
  description?: string | null;
  coverPath?: string | null;
  isSmart: boolean;
  smartRule?: SmartPlaylistRule | null;
  itemIds: string[];
  createdAt: number;
  updatedAt: number;
}

export interface PlayHistoryItem {
  id: number;
  mediaId: string;
  playedAt: number;
  durationListenedMs: number;
  item?: MediaItem;
}

export interface InsightsData {
  totalPlays: number;
  totalDurationMs: number;
  totalAudioCount: number;
  totalVideoCount: number;
  totalStreamCount: number;
  topArtists: { name: string; plays: number; durationMs: number }[];
  topGenres: { name: string; count: number }[];
  recentActivity: { day: string; plays: number; minutes: number }[];
}

export interface MediaServerInfo {
  baseUrl: string;
  token: string;
  ffmpegAvailable: boolean;
  ffmpegVersion?: string | null;
  hwEncoder?: string | null;
}

export interface ScanProgressEvent {
  folder: string;
  scannedFiles: number;
  addedOrUpdated: number;
  currentFile?: string;
  done: boolean;
}

export type StudioThemeMode = 'dark' | 'light' | 'system';

// Retained alias for backward compatibility with persisted settings & setup seeds
export type AuroraThemeId =
  | StudioThemeMode
  | 'borealis'
  | 'nebula'
  | 'solar'
  | 'emerald'
  | 'obsidian'
  | 'adaptive';

export type VisualizerMode =
  | 'aurora_silk'
  | 'prism_bars'
  | 'mirror_pulse'
  | 'solar_halo'
  | 'liquid_wave'
  | 'orbital_rings'
  | 'nebula_particles'
  | 'led_matrix'
  | 'off';

export type VisualizerColorScheme =
  | 'theme'
  | 'adaptive'
  | 'rainbow'
  | 'neon'
  | 'sunset'
  | 'mono';

export type VisualizerStageLayout = 'split' | 'stage';

export interface VisualizerSettings {
  colorScheme: VisualizerColorScheme;
  sensitivity: number; // 0.5 .. 2.0
  smoothing: number; // 0.2 .. 0.92
  stageLayout: VisualizerStageLayout;
}

export type RepeatMode = 'off' | 'all' | 'one';

export type AspectRatioMode = 'contain' | 'cover' | '16:9' | '21:9' | '4:3';

export type NavSection =
  | 'home'
  | 'music'
  | 'cinema'
  | 'streams'
  | 'playlists'
  | 'insights'
  | 'settings';

export type LanguageCode = 'vi' | 'en';

export interface EqualizerPreset {
  id: string;
  name: string;
  gains: number[]; // 10 bands: 32, 64, 125, 250, 500, 1k, 2k, 4k, 8k, 16k Hz (-12..+12 dB)
  bassBoost?: number;
}

export interface SubtitleCue {
  id: number;
  startSec: number;
  endSec: number;
  text: string;
  speaker?: string;
}

export interface SubtitleStyle {
  fontFamily: string;
  fontSize: number;
  color: string;
  bgOpacity: number;
  edgeStyle: 'shadow' | 'outline' | 'none';
  bottomOffset: number; // px
  delayMs: number;
}

export interface SyncLyricWord {
  timeSec: number;
  text: string;
}

export interface SyncLyricLine {
  timeSec: number;
  text: string;
  words?: SyncLyricWord[];
}

export interface LyricsResult {
  source: 'local' | 'embedded' | 'lrclib' | 'none';
  synced: boolean;
  lines: SyncLyricLine[];
  plainLyrics?: string | null;
}

export interface StoryboardInfo {
  spriteUrl: string;
  intervalSec: number;
  columns: number;
  rows: number;
  frameWidth: number;
  frameHeight: number;
  totalFrames: number;
}

export interface SleepTimerState {
  active: boolean;
  mode: 'minutes' | 'end_of_track';
  endsAtMs: number | null;
  fadeOutSeconds: number;
}

export interface MiniPlayerSyncPayload {
  currentItem: MediaItem | null;
  isPlaying: boolean;
  currentTime: number;
  duration: number;
  volume: number;
  muted?: boolean;
  theme: AuroraThemeId;
  language?: LanguageCode;
  windowVibrancy?: boolean;
  lowSpec?: boolean;
  adaptiveColors: [string, string, string] | null;
  artworkUrl: string | null;
  bassEnergy: number;
}

export interface AppSettings {
  theme: AuroraThemeId;
  language: LanguageCode;
  audioReactiveAurora: boolean;
  windowVibrancy: boolean;
  lowSpec?: boolean;
  minimizeToTray: boolean;
  crossfadeSeconds: number; // 0..12
  tmdbApiKey: string;
  ffmpegPath: string;
  ambilightEnabled: boolean;
  subtitleStyle: SubtitleStyle;
}
