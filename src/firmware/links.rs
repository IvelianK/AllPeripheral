// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
//! Where each maker publishes its firmware. Every address was opened, or found in a search engine when it refuses robots, in December 2026.

/// `names` are how its devices start; `vids`, only the ones that belong to it alone.
pub struct Maker {
    pub names: &'static [&'static str],
    vids: &'static [u16],
    pub url: &'static str,
    /// Just its front page: we know of none for firmware.
    pub front: bool,
}

const fn page(names: &'static [&'static str], vids: &'static [u16], url: &'static str) -> Maker {
    Maker { names, vids, url, front: false }
}

const fn front(names: &'static [&'static str], url: &'static str) -> Maker {
    Maker { names, vids: &[], url, front: true }
}

/// Models whose page is not the one of the rest of their brand.
const MODELS: &[(u16, &[u16], Maker)] = &[
    (0x054c, &[0x0ce6, 0x0df2], page(&["PlayStation"], &[], "https://controller.dl.playstation.net/controller/lang/en/fwupdater.html")),
    (0x057e, &[0x2066, 0x2067, 0x2069, 0x2073], page(&["Nintendo"], &[], "https://en-americas-support.nintendo.com/app/answers/detail/a_id/68267/")),
];

pub const MAKERS: &[Maker] = &[
    page(&["8BitDo"], &[0x2dc8], "https://support.8bitdo.com/firmware-updater.html"),
    page(&["Acer"], &[], "https://www.acer.com/us-en/support/drivers-and-manuals"),
    page(&["AJAZZ"], &[], "https://ajazzbrand.com/pages/drives"),
    page(&["Akko"], &[], "https://en.akkogear.com/download/"),
    page(&["Alienware", "Dell"], &[0x413c], "https://www.dell.com/support/home/en-us"),
    page(&["Anker", "AnkerWork"], &[0x291a], "https://us.ankerwork.com/pages/download-software"),
    page(&["Anne Pro"], &[], "https://www.hexcore.xyz/obinskit"),
    page(&["Ant Esports"], &[], "https://www.antesports.com/pages/downloads"),
    page(&["AOC"], &[], "https://www.aoc.com/uk/gaming/support"),
    page(&["Ardor Gaming", "ZET"], &[], "https://ardor-gaming.com/drivers/"),
    page(&["ASUS", "ROG", "TUF"], &[0x0b05], "https://www.asus.com/support/download-center/"),
    page(&["ATK"], &[], "https://hub.atk.pro/"),
    page(&["Attack Shark"], &[], "https://attackshark.com/pages/driver-download"),
    page(&["Audeze"], &[0x3329], "https://www.audeze.com/pages/audeze-software"),
    page(&["AULA"], &[], "https://aulagear.com/pages/downloads"),
    page(&["BIGBIG WON"], &[], "https://www.bigbigwon.com/category/page-support/"),
    page(&["Bloody"], &[], "https://www.bloody.com/en/download.php"),
    front(&["CHERRY"], "https://www.cherry.de/en-us"),
    page(&["CHERRY XTRFY"], &[], "https://cherryxtrfy.com/support/"),
    front(&["Chilkey"], "https://chilkey.com/"),
    front(&["Clevo"], "https://www.clevo.com.tw/"),
    page(&["Cooler Master"], &[0x2516], "https://www.coolermaster.com/en-global/masterplus.html"),
    page(&["Corsair"], &[0x1b1c], "https://www.corsair.com/us/en/s/downloads"),
    page(&["Cougar"], &[], "https://cougargaming.com/downloads/"),
    page(&["Creative"], &[0x041e], "https://support.creative.com/"),
    front(&["CrinEar"], "https://crinear.com/"),
    page(&["Dareu"], &[], "https://dareu.com/drivers/"),
    page(&["Dark Project"], &[], "https://darkproject.eu/drivers"),
    page(&["Darmoshark"], &[], "https://darmoshark.com/pages/mouse"),
    page(&["Das Keyboard"], &[], "https://support.daskeyboard.com/"),
    front(&["DELUX"], "https://www.deluxworld.com/en/"),
    page(&["DreamMachines"], &[], "https://dreammachines.com/en/support/"),
    page(&["DrunkDeer"], &[0x352d], "https://drunkdeer.com/pages/downloads"),
    page(&["Ducky"], &[], "https://ducky.global/pages/downloads"),
    page(&["Edifier", "HECATE"], &[0x2d99], "https://www.edifier.com/global/support"),
    page(&["EasySMX"], &[], "https://www.easysmx.com/pages/download-driver"),
    page(&["Elgato"], &[0x0fd9], "https://www.elgato.com/us/en/s/downloads"),
    page(&["Endgame Gear"], &[0x3367], "https://www.endgamegear.com/pages/downloads"),
    page(&["ENDORFY"], &[], "https://endorfy.com/en-en/pages/software-2"),
    page(&["Epomaker"], &[], "https://epomaker.com/blogs/firmware"),
    page(&["EPOS", "Sennheiser"], &[0x1395], "https://www.eposaudio.com/en-us/support/"),
    front(&["EPZ"], "https://epzaudio.com/"),
    front(&["Etekcity"], "https://etekcity.com/"),
    page(&["EVGA"], &[0x3842], "https://www.evga.com/support/download/"),
    page(&["Fantech"], &[], "https://fantechworld.com/pages/support"),
    page(&["FIFINE"], &[], "https://help.fifinedesign.com/en/"),
    page(&["FiiO", "SnowSky"], &[], "https://www.fiio.com/supports"),
    page(&["Finalmouse"], &[0x361d], "https://xpanel.finalmouse.com/"),
    page(&["FL ESPORTS"], &[], "https://www.flesports.com/index.php/home/support/"),
    page(&["Flydigi"], &[], "https://shops.flydigi.com/pages/game-center"),
    page(&["Fnatic"], &[], "https://fnatic.com/gear/op"),
    page(&["Fractal Design"], &[], "https://support.fractal-design.com/support/home"),
    front(&["G-Tune"], "https://www.mouse-jp.co.jp/"),
    page(&["G-Wolves"], &[], "https://g-wolves.com/pages/download"),
    page(&["G.Skill"], &[], "https://www.gskill.com/downloads"),
    page(&["GameSir"], &[], "https://gamesir.com/support/downloads"),
    page(&["Genesis"], &[], "https://genesis-zone.com/support"),
    page(&["Gigabyte", "AORUS"], &[], "https://www.gigabyte.com/Support/Utility/PC-Peripherals"),
    page(&["Glorious"], &[], "https://www.gloriousgaming.com/pages/software"),
    page(&["GravaStar"], &[], "https://support.gravastar.com/"),
    page(&["HATOR"], &[], "https://hator.com/pages/software-download"),
    page(&["Hitscan"], &[], "https://hitscan.com/pages/download"),
    page(&["HYTE"], &[], "https://hyte.com/nexus"),
    page(&["HyperX"], &[0x0951], "https://hyperx.com/pages/ngenuity"),
    page(&["Insta360"], &[0x2e1a], "https://www.insta360.com/download/insta360-link2"),
    page(&["INPHIC"], &[], "https://www.inphic.cn/download"),
    page(&["Incott"], &[], "https://incott.net/mouse/"),
    page(&["Jabra"], &[0x0b0e], "https://www.jabra.com/software-and-services/jabra-direct"),
    page(&["JBL"], &[], "https://www.jbl.com/quantum-engine.html"),
    front(&["KeebMonkey"], "https://www.keebmonkey.com/"),
    page(&["Keychron"], &[0x3434], "https://www.keychron.com/pages/firmware"),
    front(&["Kinera"], "https://kineraaudio.com/"),
    page(&["Kreo"], &[], "https://kontrol.kreo-tech.com/downloads"),
    page(&["Kysona"], &[], "https://www.kysona.com/support/downloads"),
    page(&["Lamzu"], &[0x373e], "https://lamzu.com/pages/download"),
    page(&["Lenovo", "Legion"], &[], "https://support.lenovo.com/"),
    front(&["LETSHUOER"], "https://letshuoer.net/"),
    page(&["Lexip"], &[], "https://www.lexip.co/en/pages/telechargements"),
    page(&["Lofree"], &[], "https://www.lofree.co/pages/download-center"),
    page(&["Logitech", "ASTRO"], &[0x046d], "https://support.logi.com/hc/articles/360024361233"),
    page(&["Machenike"], &[], "https://global.machenike.com/pages/download"),
    page(&["Mad Catz"], &[], "https://www.madcatz.com/en/Support/Downloads"),
    page(&["Mad Dog"], &[], "https://maddog.pl/wsparcie"),
    page(&["Madlions", "FGG"], &[], "https://hub.fgg.com.cn/"),
    page(&["Mars Gaming"], &[], "https://marsgaming.eu/product-downloads"),
    front(&["Marvo"], "https://www.marvo-tech.com/"),
    page(&["MCHOSE"], &[], "https://support.mchose.store/hc/en-us"),
    page(&["Microsoft", "Xbox", "Controller"], &[0x045e], "https://support.xbox.com/en-US/help/hardware-network/controller/update-xbox-wireless-controller"),
    page(&["Mionix"], &[], "https://support.mionix.net/hc/en-us/categories/201849106-Software-Manual-downloads"),
    page(&["Mirabox"], &[], "https://mirabox.net/pages/download"),
    page(&["MonsGeek"], &[], "https://www.monsgeek.com/download/"),
    page(&["Moondrop"], &[], "https://moondroplab.com/en/download"),
    page(&["Mountain"], &[], "https://mountain.gg/base-camp/"),
    page(&["MSI"], &[], "https://www.msi.com/support"),
    front(&["NiceHCK"], "https://www.nicehck.com/"),
    page(&["Ninjutso"], &[], "https://ninjutso.com/pages/download"),
    page(&["Nintendo"], &[0x057e], "https://en-americas-support.nintendo.com/app/answers/detail/a_id/26321/"),
    front(&["Nubwo"], "https://www.nubwo.co.th/"),
    page(&["NuPhy"], &[], "https://nuphy.com/pages/firmware"),
    page(&["NZXT"], &[0x1e71], "https://nzxt.com/software/cam"),
    page(&["OBSBOT"], &[0x3564], "https://www.obsbot.com/download"),
    page(&["Patriot"], &[], "https://www.patriotmemory.com/download-center"),
    page(&["Poly", "Plantronics"], &[0x047f], "https://support.hp.com/us-en/poly"),
    page(&["Pulsar"], &[0x3710], "https://www.pulsar.gg/pages/download"),
    page(&["Pwnage"], &[], "https://pwnage.com/pages/drivers"),
    page(&["Rapoo"], &[], "https://www.rapoo-eu.com/support/"),
    page(&["Razer"], &[0x1532], "https://mysupport.razer.com/app/answers/list/kw/firmware%20updater"),
    front(&["Red Square"], "https://red-square.org/"),
    page(&["Redragon"], &[], "https://redragon.com/pages/software-download"),
    page(&["ROCCAT", "Turtle Beach"], &[0x1e7d, 0x10f5], "https://support.turtlebeach.com/s/downloads"),
    page(&["Royal", "RK"], &[], "https://en.rkgaming.com/download/"),
    page(&["SayoDevice"], &[], "https://sayodevice.com"),
    page(&["Scyrox"], &[], "https://scyrox.com/pages/download"),
    page(&["Shokz"], &[], "https://pro.shokz.com/pages/shokz-connect"),
    page(&["Shure"], &[], "https://www.shure.com/en-US/support/downloads/software-firmware-archive"),
    front(&["Skyloong"], "https://skyloongtech.com/"),
    front(&["Soomfon"], "https://soomfon.com/"),
    page(&["Sony", "INZONE"], &[0x054c], "https://www.sony.com/electronics/support"),
    page(&["SteelSeries"], &[0x1038], "https://support.steelseries.com/hc/en-us"),
    front(&["Syntech"], "https://syntechhome.com/"),
    page(&["T-Dagger"], &[], "https://www.t-dagger.com/pages/download"),
    page(&["Tanchjim"], &[], "https://tanchjim.com/en/services/"),
    front(&["Tecknet"], "https://tecknet.co.uk/"),
    page(&["Teevolution"], &[], "https://www.teevolution.gg/pages/download"),
    page(&["Thermaltake"], &[0x264a], "https://thermaltake.com/pages/downloads"),
    front(&["TRN"], "https://trnaudio.com/"),
    page(&["Trust"], &[], "https://support.trust.com/hc/en-us"),
    page(&["Truthear"], &[], "https://truthear.com/download"),
    page(&["VAXEE"], &[0x3057], "https://www.vaxee.co/en/feature.php?c=usermanual"),
    page(&["VGN"], &[], "https://hub.vgnlab.com/"),
    front(&["VXE"], "https://vxe.com/"),
    page(&["WLmouse"], &[], "https://www.wlmouse.com/pages/download"),
    page(&["Wooting"], &[0x31e3], "https://wooting.io/wootility"),
    page(&["XPG"], &[], "https://www.xpg.com/en/support/xpg?tab=downloads"),
    page(&["Zowie"], &[0x1af3], "https://zowie.benq.com/en-us/support.html"),
];

/// By model, by how it is called and, last, by who made it.
pub fn find(name: &str, id: Option<(u16, u16)>) -> Option<&'static Maker> {
    let starts = |n: &&str| name.get(..n.len()).is_some_and(|s| s.eq_ignore_ascii_case(n)) && !name[n.len()..].starts_with(char::is_alphanumeric);
    MODELS.iter().find(|(vid, pids, _)| id.is_some_and(|(v, p)| v == *vid && pids.contains(&p))).map(|m| &m.2)
        .or_else(|| MAKERS.iter().find(|m| m.names.iter().any(starts)))
        .or_else(|| MAKERS.iter().find(|m| id.is_some_and(|(v, _)| m.vids.contains(&v))))
}

pub fn known(vid: u16) -> bool {
    MAKERS.iter().any(|m| m.vids.contains(&vid))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Brands whose official page we could not find, or no longer exists.
    const NONE: &[&str] = &["1STPLAYER", "AAAMAZE", "ABKO", "Acrox", "Adamantiun", "Advanced", "ADX", "AIM1Keys", "akete", "ANGRYSHARK", "Anko", "ASTROMEDA", "Atas", "ATWO", "Audiocular", "Aurora", "BFRIEND", "biaXbew", "Blackstorm", "Bladesage", "BlueFinger", "BOYI", "BRONZTURQ", "BS-Kitty-KB", "BYGG", "CAROTMAS", "COLORFUL", "ColorReco", "COMMANDION", "CoolKiller", "DAGK", "DARKALIEN", "DARKFORCE", "Deadly Inputor", "Dekay", "DEVO", "DNS", "DSPIXEL", "EDRA", "eleBite", "Evie Studio", "EvoFox", "EWEADNV", "Exibel", "FEKER", "Fire Phoenix", "Force One", "FREEWOLF", "Fuego", "Funbey", "GaiZhongGai", "GamaKay", "Gamebooster", "GAMEPOWER", "Gamepro", "GamingGen", "GANSS", "Gconic", "GeekStar", "GVSTONE", "Hammerwolf", "HANSON", "Hawk Gaming", "HOWL", "IDEEZ", "IDJ", "ikbc", "ilovbee", "IO", "JEDEL", "JINGSU", "JOOF", "Kanabo", "KBDIY", "KeyCool", "Keydous", "KEYZ", "KiiBoom", "KiiP", "Koda", "KOODO", "KOOMZE", "KUS", "Kwumsy", "leku", "LethalHub", "LinkerFoo", "Lomz", "LTCFn", "Luminkey", "LuoyiKa", "M4G", "Macro", "MageGee", "Mambasnake", "Maorbeng", "Marsback", "MechLands", "MEETION", "Menel", "MICROPACK", "Miller", "MiningBase", "MKB", "MMD", "MOKURU", "Monka", "MONSTAR", "Monstargear", "Motospeed", "MpandaMouse", "NDIY", "NeoES", "Ninjadog", "NOPPOO", "NOSHUB", "Nyfter", "NyfterUG", "ObsiCore", "OKS", "Oniverse", "OUSAID", "PIIFOX", "PLUXKB", "PSYCommu", "QuikFingers", "QwertyKeys", "RAKK", "Rampage", "RedThunder", "Risemode", "Ronin", "ROYALAXE", "ROYUAN", "SALPIDO", "SARU", "SAVIO", "SayRose", "Shadow", "SIKAKEYB", "Siukie", "SPM", "SPYSELF", "Strayfe", "Streonor", "SUNROSE", "sunsonny", "TITANHUB", "TMICE", "TNT", "TreasLin", "TTGK", "Typhoon", "URX", "Veekos", "Vensily", "VKMS", "Volkano", "Vortech", "WBLVD", "WINSTAR", "Witmod", "Womier", "Xcite", "XERON", "XinMeng", "Xpanse", "YINREN", "YUNZII", "ZADEZ", "Zaopin", "ZENITH", "击发", "叠韵创新", "咪星人", "烟雨江湖", "虎八兔", "蝴蝶", "Other"];

    #[test]
    fn every_brand_has_a_page_or_is_known_to_have_none() {
        let list = include_str!("../../docs/devices.md");
        let brands: Vec<_> = list.lines().filter_map(|l| l.strip_prefix("| [")?.split_once("](#").map(|b| b.0)).collect();
        assert!(brands.len() > 100);
        let wrong: Vec<_> = brands.into_iter().filter(|b| find(b, None).is_some() == NONE.contains(b)).collect();
        assert!(wrong.is_empty(), "{wrong:?}");
    }

    #[test]
    fn addresses_are_safe_and_each_vendor_has_one_maker() {
        let mut vids: Vec<u16> = vec![];
        for m in MAKERS.iter().chain(MODELS.iter().map(|m| &m.2)) {
            assert!(m.url.starts_with("https://") && m.url.is_ascii() && !m.url.contains([' ', '"', '<', '@']), "{}", m.url);
            vids.extend(m.vids);
        }
        let all = vids.len();
        vids.sort_unstable();
        vids.dedup();
        assert_eq!(vids.len(), all);
    }

    #[test]
    fn the_model_goes_first_then_the_name() {
        let url = |name, id| find(name, id).map(|m| m.url).unwrap_or_default();
        assert!(url("DualSense Wireless Controller", Some((0x054c, 0x0ce6))).contains("playstation"));
        assert!(url("INZONE H9", Some((0x054c, 0x0e53))).contains("sony.com"));
        assert!(url("MSI laptop keyboard (2023)", Some((0x1038, 0x113a))).contains("msi.com"));
        assert!(url("USB Receiver", Some((0x046d, 0xc547))).contains("logi.com"));
        assert!(url("Razerish thing", None).is_empty() && url("", Some((1, 2))).is_empty() && url("é", None).is_empty());
    }
}
