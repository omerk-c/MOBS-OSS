# MOBS desktop UI design specification

## Visual direction
- Modern, restrained, human-designed desktop application. Dark charcoal/near-black and neutral gray surfaces, subtle gradients only where they add depth. No generic AI dashboard aesthetic, oversized glowing cards, neon overload, fake metrics, glassmorphism everywhere, or excessive gradients.
- Clear typography, deliberate spacing, consistent iconography, subtle borders, restrained rounding, strong focus/hover/disabled states and accessible contrast.
- Micro-interactions about 120–180 ms; respect reduced-motion settings. Loading/progress indicators reflect real work; never fake activity.
- Implement the desktop UI in Tauri 2 + React + TypeScript + Tailwind; keep design tokens centralized and reusable.

## Required navigation
- Home / instances
- Create server wizard
- Mod explorer and mod selection basket
- Modpack import
- Instance detail: console, mods, files, settings
- Global Settings page (must be functional)

## Settings page
- Language (Turkish default), theme (dark default), animations/reduced motion, downloads/cache directory, default instance directory, Java executable selection, default RAM, update/version cache refresh, diagnostics/log path.
- Separate server instance settings from global application settings.
- Show confirmation for dangerous operations and explain what is changed.

## UX acceptance
- Fully keyboard navigable where practical, clear error/retry states, cancellation for downloads/install, no placeholder controls, no hardcoded fake server statistics.
- Wizard must expose loader + Minecraft version compatibility before install; support mod-first version planning.
