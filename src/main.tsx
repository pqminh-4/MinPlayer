import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';
import '@/styles/fonts.css';
import '@/styles/aurora.css';
import { applyStudioThemeToDocument, normalizeStudioTheme } from '@/styles/themes';
import App from './App';

// Synchronously apply cached theme before first paint to eliminate Dark -> Light startup flash
try {
  const cachedTheme = localStorage.getItem('minplayer_theme_cache');
  if (cachedTheme) {
    applyStudioThemeToDocument(normalizeStudioTheme(cachedTheme));
  }
} catch {
  // Ignore unavailable storage
}

createRoot(document.getElementById('root')!).render(
  <StrictMode>
    <App />
  </StrictMode>,
);
