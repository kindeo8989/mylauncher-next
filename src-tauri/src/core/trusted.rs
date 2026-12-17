// 받기를 믿을 서버 목록. 파일 받기(game/setup/download.rs)가 쓴다.
// - 다른 서버로 넘어가는 주소(리다이렉트)는 모든 받기에서 한 단계씩 이 목록에 있는지 본다.
// - 지문(sha1)이 없는 파일은 처음 주소도 이 목록에 있을 때만 받는다.
// 모두 https만. 새 서버를 쓰려면 여기에 더하고 시험을 맞춘다.
use url::Url;

pub const TRUSTED_HOSTS: &[&str] = &[
    // Mojang (버전 목록·본체·라이브러리·에셋·Java)
    "piston-meta.mojang.com",
    "piston-data.mojang.com",
    "launchermeta.mojang.com",
    "launcher.mojang.com",
    "libraries.minecraft.net",
    "resources.download.minecraft.net",
    // 모드 로더 (Forge·NeoForge·Fabric·Quilt)와 maven 중앙 저장소
    "maven.minecraftforge.net",
    "files.minecraftforge.net",
    "maven.neoforged.net",
    "meta.fabricmc.net",
    "maven.fabricmc.net",
    "meta.quiltmc.org",
    "maven.quiltmc.org",
    "repo1.maven.org",
    // 서버 프로그램 (Paper·Purpur·Spigot BuildTools)
    "fill.papermc.io",
    "fill-data.papermc.io",
    "api.purpurmc.org",
    "hub.spigotmc.org",
    // 모드·모드팩 (Modrinth, GitHub·GitLab 첨부, CurseForge CDN, FTB)
    "cdn.modrinth.com",
    "github.com",
    "raw.githubusercontent.com",
    "objects.githubusercontent.com",
    "release-assets.githubusercontent.com",
    "gitlab.com",
    "edge.forgecdn.net",
    "mediafilez.forgecdn.net",
    "files.feed-the-beast.com",
    "cdn.feed-the-beast.com",
];

// 한 번 받을 때 따라갈 리다이렉트 수
pub const MAX_REDIRECTS: usize = 5;

// 지문(sha1)도 크기도 모르는 파일의 크기 상한: 4GiB.
// 지문 없는 받기는 Fabric 서버 jar(수 MB)·CurseForge 모드팩(보통 수십~수백 MB, 큰 것도 1~2GB 이하)이라 넉넉히 잡았다.
// 목적은 잘못된 서버가 디스크를 가득 채우는 것을 막는 것이다.
pub const MAX_UNVERIFIED_BYTES: u64 = 4 * 1024 * 1024 * 1024;

pub fn is_trusted_url(u: &Url) -> bool {
    u.scheme() == "https" && u.host_str().is_some_and(|h| TRUSTED_HOSTS.contains(&h.to_ascii_lowercase().as_str())) && u.username().is_empty() && u.password().is_none()
}

pub fn is_trusted(url: &str) -> bool {
    Url::parse(url).is_ok_and(|u| is_trusted_url(&u))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trusted_hosts_only_https() {
        for ok in [
            "https://piston-data.mojang.com/v1/objects/a/server.jar",
            "https://edge.forgecdn.net/files/1/2/a.jar",
            "https://mediafilez.forgecdn.net/files/1/2/a.jar",
            "https://release-assets.githubusercontent.com/x?y=1",
            "https://maven.minecraftforge.net/a.jar",
            "https://MAVEN.neoforged.net/a.jar",
        ] {
            assert!(is_trusted(ok), "{ok}");
        }
        for bad in [
            "http://maven.minecraftforge.net/a.jar",
            "https://evil.example/a.jar",
            "https://github.com.evil.com/a.jar",
            "https://cdn.modrinth.com.evil.io/a.jar",
            "https://user:pw@github.com/a.jar",
            "https://evil.com/@github.com/a.jar",
            "ftp://github.com/a",
            "not a url",
            "",
        ] {
            assert!(!is_trusted(bad), "{bad}");
        }
    }

    #[test]
    fn list_is_lowercase_and_unique() {
        for h in TRUSTED_HOSTS {
            assert_eq!(*h, h.to_ascii_lowercase());
        }
        let mut v = TRUSTED_HOSTS.to_vec();
        v.sort_unstable();
        v.dedup();
        assert_eq!(v.len(), TRUSTED_HOSTS.len());
    }
}
