import { Link, Head, usePage, router } from '@inertiajs/react';
import { useEffect, useState } from 'react';
import type { ReactNode } from 'react';

import Icon, { type IconName } from '../components/Icon';
import OperatorPanel from '../components/OperatorPanel';
import ModeWatermark from '../components/ModeWatermark';
import type { Mode, SharedProps } from '../types';

type NavItem = {
    href: string;
    label: string;
    hint: string;
    icon: IconName;
};

const LIVE_NAV: NavItem[] = [
    { href: '/live', label: 'Live', hint: 'Status MAGMA', icon: 'live' },
    { href: '/posko', label: 'Posko', hint: 'Kehadiran & respons', icon: 'posko' },
    { href: '/booking', label: 'Booking', hint: 'Cek keterpaparan rute', icon: 'booking' },
    { href: '/audit', label: 'Audit', hint: 'Ledger & log transparansi', icon: 'audit' },
    { href: '/evaluasi', label: 'Evaluasi', hint: 'Metrik replay', icon: 'evaluasi' },
];

const DEMO_NAV: NavItem[] = [{ href: '/simulasi', label: 'Simulasi', hint: 'Skenario sintetis', icon: 'simulasi' }];

type Unit = 'BPBD' | 'Basecamp Pendakian';

/**
 * The two units share one shell but not one workspace. BPBD runs command and
 * response (MAGMA status, headcount, EWS, audit, revocation); Basecamp runs
 * trip registration and hiker operations (booking, device QR, headcount).
 * Both still read the same ledger and mode from the server.
 */
const UNIT_PROFILES: Record<
    Unit,
    { home: string; nav: string[]; panelTab: 'perangkat' | 'peringatan' | 'pencabutan'; blurb: string }
> = {
    BPBD: {
        home: '/live',
        nav: ['/live', '/posko', '/audit', '/evaluasi', '/simulasi'],
        panelTab: 'peringatan',
        blurb: 'Komando & respons: status MAGMA, headcount, EWS, audit, pencabutan.',
    },
    'Basecamp Pendakian': {
        home: '/booking',
        nav: ['/booking', '/posko', '/live', '/simulasi'],
        panelTab: 'perangkat',
        blurb: 'Registrasi & operasi pendaki: booking, QR perangkat, headcount jalur.',
    },
};

type Props = {
    title: string;
    description: string;
    mode?: Mode;
    children: ReactNode;
};

export default function AppLayout({ title, description, mode, children }: Props) {
    const { url, props } = usePage<SharedProps & { mode?: Mode }>();
    const current = url.split('?')[0] ?? url;
    // Every console page renders the server's operating mode. The page prop wins
    // when present; otherwise the mode shared by the route is used, never a
    // hard-coded LIVE.
    const activeMode: Mode = mode ?? props.mode ?? 'SIMULASI';
    const [operatorUnit, setOperatorUnit] = useState<Unit>(() =>
        typeof window !== 'undefined' && window.localStorage.getItem('gfc_unit') === 'basecamp'
            ? 'Basecamp Pendakian'
            : 'BPBD',
    );
    const [panelOpen, setPanelOpen] = useState(false);

    useEffect(() => {
        window.localStorage.setItem('gfc_unit', operatorUnit === 'Basecamp Pendakian' ? 'basecamp' : 'bpbd');
    }, [operatorUnit]);

    const profile = UNIT_PROFILES[operatorUnit];
    const liveNav = LIVE_NAV.filter((item) => profile.nav.includes(item.href));
    const demoNav = DEMO_NAV.filter((item) => profile.nav.includes(item.href));

    const switchUnit = (next: Unit) => {
        setOperatorUnit(next);
        const target = UNIT_PROFILES[next];
        // A unit switch changes the workspace: move to its home when the current
        // page is not part of that unit's nav.
        if (!target.nav.includes(current)) {
            router.visit(target.home);
        }
    };

    return (
        <div className="gfc-dark min-h-screen bg-[#0B1120] text-slate-100">
            <Head title={`${title} | GeoForceCare`} />
            <div className="flex min-h-screen">
                <aside className="hidden w-[248px] shrink-0 flex-col border-r border-slate-200/80 bg-white lg:flex">
                    <Link
                        href="/live"
                        className="flex h-[76px] flex-col items-start justify-center gap-0.5 border-b border-slate-100 px-6"
                    >
                        <img alt="GeoForceCare" className="h-9 w-auto" height={36} src="/logo-terang.svg" width={172} />
                        <span className="text-[10px] text-slate-400">Infrastruktur kehadiran</span>
                    </Link>

                    <nav aria-label="Navigasi utama" className="flex-1 overflow-y-auto px-3 py-5">
                        <p className="mb-3 px-3 text-[10px] font-bold uppercase tracking-[0.16em] text-slate-400">
                            Ruang kerja
                        </p>
                        <div className="space-y-1">
                            {liveNav.map((item) => (
                                <NavLink active={current === item.href} item={item} key={item.href} />
                            ))}
                        </div>

                        {demoNav.length > 0 && (
                            <>
                                <p className="mb-3 mt-8 px-3 text-[10px] font-bold uppercase tracking-[0.16em] text-slate-400">
                                    Demo
                                </p>
                                <div className="space-y-1">
                                    {demoNav.map((item) => (
                                        <NavLink active={current === item.href} item={item} key={item.href} />
                                    ))}
                                </div>
                            </>
                        )}
                    </nav>

                    <div className="border-t border-slate-100 px-6 py-4 text-[10px] leading-4 text-slate-400">
                        <p className="font-semibold text-slate-500">GeoForceCare v0.1</p>
                        <p className="mt-1 font-semibold text-slate-500">Unit: {operatorUnit}</p>
                        <p className="mt-1">{profile.blurb}</p>
                        <p className="mt-1">Lingkungan demo. Bukan kanal peringatan resmi PVMBG.</p>
                    </div>
                </aside>

                <div className="flex min-w-0 flex-1 flex-col">
                    <header className="flex min-h-[72px] flex-wrap items-center justify-between gap-3 border-b border-slate-200/80 bg-white/90 px-4 py-3 backdrop-blur sm:px-6 xl:px-8">
                        <div className="flex min-w-0 items-center gap-3">
                            <img
                                alt=""
                                aria-hidden="true"
                                className="h-9 w-9 shrink-0 lg:hidden"
                                height={36}
                                src="/ikon-terang.svg"
                                width={36}
                            />
                            <div className="min-w-0">
                                <p className="text-[11px] text-slate-400">
                                    GeoForceCare <span className="px-1">/</span>{' '}
                                    {activeMode === 'SIMULASI' ? 'Demonstrasi' : 'Pemantauan'}
                                </p>
                                <h1 className="mt-0.5 truncate text-sm font-bold tracking-tight">{title}</h1>
                            </div>
                        </div>

                        <div className="flex flex-wrap items-center justify-end gap-2.5">
                            <ModeBadge mode={activeMode} />
                            <label className="flex items-center gap-1.5">
                                <span className="text-[9px] font-bold uppercase tracking-wider text-slate-400">
                                    Unit
                                </span>
                                <span className="sr-only">Unit operator</span>
                                <select
                                    className="rounded-full border border-slate-200 bg-white px-2.5 py-1.5 text-[10px] font-bold text-slate-600 outline-none focus:border-emerald-300"
                                    onChange={(event) => switchUnit(event.target.value as Unit)}
                                    value={operatorUnit}
                                >
                                    <option value="BPBD">BPBD</option>
                                    <option value="Basecamp Pendakian">Basecamp Pendakian</option>
                                </select>
                            </label>
                            <button
                                className="rounded-full bg-emerald-800 px-3 py-1.5 text-[10px] font-bold text-white transition hover:bg-emerald-700"
                                onClick={() => setPanelOpen(true)}
                                type="button"
                            >
                                Panel Operator
                            </button>
                            <span className="hidden h-8 w-px bg-slate-200 sm:block" />
                            <span className="hidden text-right sm:block">
                                <span className="block text-[11px] font-semibold text-slate-700">
                                    {activeMode === 'SIMULASI' ? 'Skenario sintetis' : 'Posko pemantauan'}
                                </span>
                                <span className="mt-0.5 block text-[10px] text-slate-400">
                                    {activeMode === 'SIMULASI'
                                        ? 'Tidak membaca data LIVE'
                                        : 'Data resmi ditampilkan apa adanya'}
                                </span>
                            </span>
                        </div>
                    </header>

                    <nav
                        aria-label="Navigasi utama (layar kecil)"
                        className="flex gap-1 overflow-x-auto border-b border-slate-200/80 bg-white px-3 py-2 lg:hidden"
                    >
                        {[...liveNav, ...demoNav].map((item) => (
                            <Link
                                aria-current={current === item.href ? 'page' : undefined}
                                className={`shrink-0 rounded-lg px-3 py-1.5 text-[11px] font-semibold transition ${
                                    current === item.href
                                        ? 'bg-emerald-50 text-emerald-800'
                                        : 'text-slate-500 hover:bg-slate-50 hover:text-slate-800'
                                }`}
                                href={item.href}
                                key={item.href}
                            >
                                {item.label}
                            </Link>
                        ))}
                    </nav>

                    {activeMode === 'SIMULASI' && (
                        <div className="border-b border-amber-200 bg-amber-50 px-4 py-2.5 text-[11px] font-semibold text-amber-900 sm:px-6 xl:px-8">
                            Mode SIMULASI — seluruh data pada layar ini sintetis dan tidak pernah dibaca oleh mode LIVE.
                        </div>
                    )}

                    <div className="border-b border-slate-200/60 px-4 py-3 sm:px-6 xl:px-8">
                        <p className="max-w-3xl text-[11px] leading-5 text-slate-500">{description}</p>
                    </div>

                    <main className="mx-auto w-full max-w-[1440px] flex-1 px-4 py-5 sm:px-6 sm:py-6 xl:px-8">
                        {children}
                    </main>

                    <footer className="border-t border-slate-200/80 px-4 py-4 text-[10px] leading-4 text-slate-400 sm:px-6 xl:px-8">
                        <p>
                            GeoForceCare — infrastruktur kehadiran dan kesiapan respons. Bukan kanal peringatan resmi
                            PVMBG.
                        </p>
                        <p className="mt-1">
                            Data status gunung api: MAGMA Indonesia, PVMBG, ditampilkan apa adanya. Peta dasar:
                            OpenStreetMap (ODbL) melalui PMTiles self-host.
                        </p>
                    </footer>
                </div>
            </div>

            <OperatorPanel
                mode={activeMode}
                onClose={() => setPanelOpen(false)}
                open={panelOpen}
                unit={operatorUnit}
            />

            {activeMode === 'SIMULASI' && <ModeWatermark />}
        </div>
    );
}

function NavLink({ item, active }: { item: NavItem; active: boolean }) {
    return (
        <Link
            aria-current={active ? 'page' : undefined}
            className={`flex items-start gap-3 rounded-xl px-3 py-2.5 transition ${
                active ? 'bg-emerald-50 text-emerald-900' : 'text-slate-500 hover:bg-slate-50 hover:text-slate-800'
            }`}
            href={item.href}
        >
            <Icon
                className={`mt-0.5 h-4 w-4 shrink-0 ${active ? 'text-emerald-700' : 'text-slate-400'}`}
                name={item.icon}
            />
            <span className="min-w-0">
                <span className="block text-sm font-semibold">{item.label}</span>
                <span className="mt-0.5 block text-[10px] font-normal text-slate-400">{item.hint}</span>
            </span>
        </Link>
    );
}

function ModeBadge({ mode }: { mode: Mode }) {
    const simulasi = mode === 'SIMULASI';

    return (
        <span
            className={`inline-flex items-center gap-2 rounded-full border px-3 py-1.5 text-[10px] font-bold ${
                simulasi
                    ? 'border-amber-200 bg-amber-50 text-amber-800'
                    : 'border-emerald-200 bg-emerald-50 text-emerald-800'
            }`}
        >
            <span className={`h-1.5 w-1.5 rounded-full ${simulasi ? 'bg-amber-500' : 'bg-emerald-500'}`} />
            {simulasi ? 'MODE SIMULASI' : 'MODE LIVE'}
        </span>
    );
}
