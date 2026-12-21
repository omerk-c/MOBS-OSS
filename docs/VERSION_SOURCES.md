# Live Minecraft version policy (checked 2026-11-08)
Official Minecraft Java Edition 26.3 was released on 2026-09-15 (Wilderness Bound): https://www.minecraft.net/en-us/article/minecraft-java-edition-26-3
Minecraft introduced year-based numbering starting 2026: https://www.minecraft.net/en-us/article/minecraft-new-version-numbering-system
Official release changelogs: https://feedback.minecraft.net/hc/en-us/sections/360001186971-Release-Changelogs
Minecraft version manifest: https://piston-meta.mojang.com/mc/game/version_manifest_v2.json (verify response/schema at runtime).
Fabric: https://meta.fabricmc.net/ and https://fabricmc.net/use/server/
Forge: https://files.minecraftforge.net/ and https://files.minecraftforge.net/net/minecraftforge/forge/promotions_slim.json (verify current endpoints and policies).
Modrinth API: https://docs.modrinth.com/api/ and modpack format https://support.modrinth.com/en/articles/8802351-modrinth-modpack-format-mrpack
CurseForge: https://docs.curseforge.com/ (key/permissions may be required).

Critical: never hardcode latest=26.3; future releases/patches may supersede it. Distinguish Java from Bedrock; show release/snapshot and fetch timestamp. Never infer Forge/Fabric support solely from game release existence.
