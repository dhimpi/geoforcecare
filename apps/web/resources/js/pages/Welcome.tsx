import { Head } from '@inertiajs/react';

// Release assets are configured at build time. Both variables may point to
// separate APKs (hiker / krb_resident). Rebuild the release before changing
// these URLs: the fallback must always reference a build that contains the
// current Android fixes.
const FALLBACK_APK_URLS = {
    hiker: 'https://github.com/dhimpi/geoforcecare/releases/download/v0.3.1/geoforcecare-hiker-0.3.1-debug.apk',
    krb_resident: 'https://github.com/dhimpi/geoforcecare/releases/download/v0.3.1/geoforcecare-krb-0.3.1-debug.apk',
} as const;
const APK_URLS: Record<'hiker' | 'krb_resident', string> = {
    hiker: import.meta.env.VITE_APK_HIKER_URL || FALLBACK_APK_URLS.hiker,
    krb_resident: import.meta.env.VITE_APK_KRB_URL || FALLBACK_APK_URLS.krb_resident,
};

const DOWNLOADS = [
    {
        kind: 'hiker' as const,
        title: 'Aplikasi Pendaki',
        badge: 'kind = "hiker"',
        description:
            'Registrasi perjalanan pendakian, pemancar sinyal beacon BLE 13 byte, dan penerimaan peringatan dini gunung api.',
        label: 'Download APK Pendaki',
    },
    {
        kind: 'krb_resident' as const,
        title: 'Aplikasi Masyarakat KRB',
        badge: 'kind = "krb_resident"',
        description:
            'Penerimaan peringatan dini EWS 77 byte bagi warga Kawasan Rawan Bencana dan relay bundel data saat jaringan seluler terputus.',
        label: 'Download APK Masyarakat KRB',
    },
];

export default function Welcome() {
    return (
        <>
            <Head title="GeoForceCare" />

            <div className="flex min-h-screen flex-col items-center bg-[#FDFDFC] p-6 text-[#1b1b18] lg:justify-center lg:p-8 dark:bg-[#0a0a0a]">
                <header className="w-full max-w-4xl">
                    <div className="flex items-center gap-3">
                        <img alt="" aria-hidden="true" className="h-10 w-10 rounded-xl" src="/ikon-terang.svg" />
                        <div>
                            <p className="text-[15px] font-semibold text-[#1b1b18] dark:text-[#EDEDEC]">GeoForceCare</p>
                            <p className="text-[11px] font-medium uppercase tracking-[0.16em] text-[#706f6c] dark:text-[#A1A09A]">
                                Infrastruktur kehadiran
                            </p>
                        </div>
                    </div>

                    <h1 className="mt-6 max-w-2xl text-xl font-semibold leading-8 text-[#1b1b18] dark:text-[#EDEDEC]">
                        Peringatan resmi menjadi tindakan, dengan catatan pasti siapa yang berada di zona bahaya.
                    </h1>
                    <p className="mt-2 max-w-2xl text-[13px] leading-6 text-[#706f6c] dark:text-[#A1A09A]">
                        GeoForceCare mencatat kehadiran pendaki dan warga KRB lewat beacon BLE bertanda tangan, menyebarkan
                        peringatan ke jalur tanpa sinyal, dan memberi posko SAR daftar perjalanan yang belum merespons.
                        Status dan rekomendasi gunung api tetap berasal dari MAGMA Indonesia, PVMBG, apa adanya.
                    </p>
                    <div className="mt-4 flex flex-wrap items-center gap-3">
                        <a
                            className="inline-flex items-center rounded-sm border border-black bg-[#0B5D4B] px-4 py-2 text-[12px] font-medium text-white transition hover:bg-[#094d3e] dark:border-[#eeeeec]"
                            href="/live"
                        >
                            Buka konsol operator
                        </a>
                        <span className="text-[11px] leading-4 text-[#706f6c] dark:text-[#A1A09A]">
                            Bukan kanal peringatan resmi PVMBG.
                        </span>
                    </div>
                </header>

                <section className="mt-8 w-full max-w-4xl" aria-labelledby="unduh-aplikasi">
                    <div className="flex flex-wrap items-end justify-between gap-3">
                        <div>
                            <p className="text-[11px] font-medium uppercase tracking-[0.16em] text-[#706f6c] dark:text-[#A1A09A]">
                                GeoForceCare
                            </p>
                            <h2 className="mt-1 text-xl font-semibold text-[#1b1b18] dark:text-[#EDEDEC]" id="unduh-aplikasi">
                                Unduh aplikasi mobile
                            </h2>
                        </div>
                        <p className="max-w-md text-[12px] leading-5 text-[#706f6c] dark:text-[#A1A09A]">
                            Dua peran, satu protokol kehadiran. Pilih berkas sesuai peran perangkat; pasangan kunci dibuat
                            di Android Keystore saat aktivasi.
                        </p>
                    </div>

                    <div className="mt-4 grid gap-4 sm:grid-cols-2">
                        {DOWNLOADS.map((item) => {
                            const href = APK_URLS[item.kind];
                            return (
                                <article
                                    className="flex flex-col rounded-lg bg-white p-6 text-[13px] leading-[20px] shadow-[inset_0px_0px_0px_1px_rgba(26,26,0,0.16)] dark:bg-[#161615] dark:text-[#EDEDEC] dark:shadow-[inset_0px_0px_0px_1px_#fffaed2d]"
                                    key={item.kind}
                                >
                                    <div className="flex items-center gap-3">
                                        <img alt="" aria-hidden="true" className="h-10 w-10 rounded-xl" src="/ikon-terang.svg" />
                                        <div>
                                            <p className="text-[10px] font-mono uppercase tracking-wider text-[#706f6c] dark:text-[#A1A09A]">
                                                {item.badge}
                                            </p>
                                            <h3 className="text-[15px] font-semibold text-[#1b1b18] dark:text-[#EDEDEC]">
                                                {item.title}
                                            </h3>
                                        </div>
                                    </div>
                                    <p className="mt-3 flex-1 text-[#706f6c] dark:text-[#A1A09A]">{item.description}</p>
                                    <a
                                        className="mt-5 inline-flex items-center justify-center rounded-sm border border-black bg-[#0B5D4B] px-5 py-2 text-sm font-medium leading-normal text-white transition hover:bg-[#094d3e] dark:border-[#eeeeec]"
                                        href={href}
                                        rel="noreferrer noopener"
                                        target="_blank"
                                    >
                                        {item.label}
                                    </a>
                                </article>
                            );
                        })}
                    </div>
                    <p className="mt-3 text-[11px] leading-4 text-[#706f6c] dark:text-[#A1A09A]">
                        Aplikasi bukan kanal peringatan resmi PVMBG. Status gunung api tetap berasal dari MAGMA Indonesia,
                        PVMBG.
                    </p>
                </section>

                <footer className="mt-8 w-full max-w-4xl border-t border-[#e3e3e0] pt-4 text-[11px] leading-5 text-[#706f6c] dark:border-[#3E3E3A] dark:text-[#A1A09A]">
                    Peta dasar: OpenStreetMap (ODbL) melalui arsip PMTiles yang di-host sendiri. Data uji bertanda
                    SIMULASI tidak pernah dibaca oleh mode LIVE.
                </footer>
            </div>
        </>
    );
}
