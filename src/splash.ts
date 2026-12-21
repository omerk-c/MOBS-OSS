import {invoke} from '@tauri-apps/api/core';
import type {UpdateCheck} from './lib/types';
import './splash.css';

const isTr = navigator.language.toLowerCase().startsWith('tr');
const status = document.querySelector<HTMLElement>('#splash-status')!;
const hint = document.querySelector<HTMLElement>('#splash-hint')!;
const openButton = document.querySelector<HTMLButtonElement>('#splash-open')!;
const version = document.querySelector<HTMLElement>('#splash-version')!;
version.textContent = 'v0.8.0-rc.9';
status.textContent = isTr ? 'Güncellemeler kontrol ediliyor…' : 'Checking for updates…';
hint.textContent = isTr ? 'Dünyalarına ve ayarlarına dokunulmaz.' : 'Your worlds and settings will not be changed.';
openButton.textContent = isTr ? 'MOBS’u aç' : 'Open MOBS';
let finished = false;
async function finish() {
  if (finished) return;
  finished = true;
  try { await invoke('finish_splash'); }
  catch { status.textContent = isTr ? 'Ana pencere açılıyor…' : 'Opening the main window…'; }
}
openButton.addEventListener('click', () => {void finish();});
// Never trap a user on the splash if the network is slow or commands fail.
const watchdog = window.setTimeout(() => {void finish();}, 6500);
(async () => {
  try {
    const result = await invoke<UpdateCheck>('check_for_updates');
    if (finished) return;
    if (result.status === 'available' && !result.skipped) {
      status.textContent = isTr ? `Yeni sürüm: ${result.latest_version}` : `Update found: ${result.latest_version}`;
      hint.textContent = isTr ? 'Ayrıntıları MOBS içinden görebilirsin. Kurulum için onay gerekir.' : 'Review it inside MOBS. Nothing will install automatically.';
    } else if (result.status === 'current') {
      status.textContent = isTr ? 'Güncelsin.' : 'MOBS is up to date.';
    } else if (result.status === 'disabled') {
      status.textContent = isTr ? 'Bu sürümde güncelleme denetimi kapalı.' : 'Update checks are disabled for this build.';
    } else {
      status.textContent = isTr ? 'Güncelleme denetlenemedi; çevrimdışı devam edebilirsin.' : 'Update check unavailable; you can continue offline.';
    }
  } catch {
    status.textContent = isTr ? 'Güncelleme denetlenemedi.' : 'Update check unavailable.';
  } finally {
    if (!finished) {
      window.clearTimeout(watchdog);
      window.setTimeout(() => {void finish();}, 900);
    }
  }
})();
