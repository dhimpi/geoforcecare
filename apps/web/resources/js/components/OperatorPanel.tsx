import QRCode from 'qrcode';
import { useCallback, useEffect, useMemo, useState } from 'react';

import type { Mode } from '../types';

type Props = {
    open: boolean;
    onClose: () => void;
    mode: Mode;
    unit: string;
};

type Tab = 'perangkat' | 'peringatan' | 'pencabutan';
type DeviceKind = 'hiker' | 'krb_resident';

const TAB_LABELS: Record<Tab, string> = {
    perangkat: 'Perangkat & QR',
    peringatan: 'Peringatan EWS',
    pencabutan: 'Pencabutan',
};

/** BPBD leads with warning/revocation work; Basecamp leads with trip/QR work. */
const UNIT_TABS: Record<string, Tab[]> = {
    BPBD: ['peringatan', 'pencabutan', 'perangkat'],
    'Basecamp Pendakian': ['perangkat', 'peringatan'],
};

type ApiResult<T> = {
    ok: boolean;
    status: number;
    data: T | null;
    error: string | null;
};

type StatusPayload = {
    service?: string;
    persisted_ledger_records?: number;
    active_signed_alerts?: number;
    mode_isolation?: string[];
};

type ActiveAlert = {
    alert_id: string;
    mode: Mode;
    source: string;
    volcano_code: string;
    level_text: string;
    recommendation_text: string;
    zone_ref: string;
    expires_at: number;
    signed_alert_json: string;
    ews_fragments: string[];
};

type FragmentsPayload = {
    ok: boolean;
    alert_id: string;
    count: number;
    fragments: string[];
    ews_payload_hex: string;
    ews_alert_ref: string;
};

type IssueResponse = {
    ok: boolean;
    ews_alert_ref?: string;
    ews_fragments?: string[];
    active_alert_count?: number;
};

type RevocationResponse = {
    ok: boolean;
    revocation?: { seq_no?: number; revoked_device_ids?: unknown[]; revoked_trip_ids?: unknown[] };
};

type QrState = {
    kind: DeviceKind;
    payload: Record<string, unknown>;
    dataUrl: string;
    bookingToken?: string;
    deviceKey?: string;
    tripId?: string;
};

const TOKEN_KEY = 'gfc_admin_token';
const UNIT_KEY = 'gfc_unit';

function randomHex(bytes: number): string {
    const buffer = new Uint8Array(bytes);
    crypto.getRandomValues(buffer);
    return Array.from(buffer, (value) => value.toString(16).padStart(2, '0')).join('');
}

function hexToBytes(hex: string): number[] {
    const clean = hex.trim().replace(/[^0-9a-fA-F]/g, '');
    if (clean.length % 2 !== 0) return [];
    const out: number[] = [];
    for (let index = 0; index < clean.length; index += 2) {
        out.push(parseInt(clean.slice(index, index + 2), 16));
    }
    return out;
}

function splitHexList(raw: string): string[] {
    return raw
        .split(/[\s,;]+/)
        .map((value) => value.trim().toLowerCase())
        .filter((value) => value.length > 0);
}

async function api<T>(
    path: string,
    options: { method?: string; body?: unknown; token?: string | null } = {},
): Promise<ApiResult<T>> {
    const headers: Record<string, string> = { Accept: 'application/json' };
    if (options.body !== undefined) headers['Content-Type'] = 'application/json';
    if (options.token) headers.Authorization = `Bearer ${options.token}`;

    try {
        const response = await fetch(path, {
            method: options.method ?? 'GET',
            headers,
            body: options.body === undefined ? undefined : JSON.stringify(options.body),
        });
        const data = (await response.json().catch(() => null)) as (T & { error?: string; message?: string }) | null;
        if (!response.ok) {
            return {
                ok: false,
                status: response.status,
                data,
                error: data?.error ?? data?.message ?? `HTTP ${response.status}`,
            };
        }
        return { ok: true, status: response.status, data, error: null };
    } catch {
        return { ok: false, status: 0, data: null, error: 'Server tidak dapat dihubungi.' };
    }
}

const LABEL = 'text-[10px] font-bold uppercase tracking-wider text-slate-400';
const INPUT =
    'mt-1 w-full rounded-xl border border-slate-200 bg-white px-3 py-2 text-[11px] text-slate-700 outline-none focus:border-emerald-300';
const PRIMARY =
    'rounded-xl bg-emerald-800 px-4 py-2.5 text-[11px] font-bold text-white transition hover:bg-emerald-700 disabled:cursor-not-allowed disabled:bg-slate-200 disabled:text-slate-400';
const GHOST =
    'rounded-xl border border-slate-200 bg-white px-3 py-2 text-[10px] font-bold text-slate-600 transition hover:border-emerald-300 disabled:cursor-not-allowed disabled:text-slate-400';

export default function OperatorPanel({ open, onClose, mode, unit }: Props) {
    const [tab, setTab] = useState<Tab>('perangkat');
    const [kind, setKind] = useState<DeviceKind>('hiker');
    const [token, setToken] = useState('');
    const [status, setStatus] = useState<StatusPayload | null>(null);
    const [statusError, setStatusError] = useState<string | null>(null);

    // Registration (hiker)
    const [volcanoCode, setVolcanoCode] = useState('MAR');
    const [epochStart, setEpochStart] = useState(() => Math.floor(Date.now() / 900_000));
    const [epochEnd, setEpochEnd] = useState(() => Math.floor(Date.now() / 900_000) + 96);
    const [registerError, setRegisterError] = useState<string | null>(null);
    const [registering, setRegistering] = useState(false);
    const [qr, setQr] = useState<QrState | null>(null);

    // Alerts
    const [alerts, setAlerts] = useState<ActiveAlert[]>([]);
    const [alertsError, setAlertsError] = useState<string | null>(null);
    const [alertId, setAlertId] = useState(() => `alert-${Date.now()}`);
    const [alertVolcano, setAlertVolcano] = useState('MAR');
    const [levelText, setLevelText] = useState('Level II (Waspada)');
    const [recommendationText, setRecommendationText] = useState(
        'Contoh SIMULASI: tidak beraktivitas di dalam radius 3 km dari kawah.',
    );
    const [ttlSecs, setTtlSecs] = useState(3600);
    const [zoneRef, setZoneRef] = useState('zone-marapi-3km');
    // LIVE: MAGMA's own publication time, copied by the operator from the report.
    // Never defaulted to "now": the signed alert would claim MAGMA published it then.
    const [magmaPublished, setMagmaPublished] = useState('');
    const [issueResult, setIssueResult] = useState<string | null>(null);
    const [issueError, setIssueError] = useState<string | null>(null);
    const [alertAction, setAlertAction] = useState<Record<string, string>>({});
    const [fragments, setFragments] = useState<Record<string, FragmentsPayload>>({});
    const [busyAlert, setBusyAlert] = useState<string | null>(null);

    // Revocation
    const [revokedDevices, setRevokedDevices] = useState('');
    const [revokedTrips, setRevokedTrips] = useState('');
    const [seqNo, setSeqNo] = useState('');
    const [revokeResult, setRevokeResult] = useState<string | null>(null);
    const [revokeError, setRevokeError] = useState<string | null>(null);

    useEffect(() => {
        if (!open) return;
        setToken(window.sessionStorage.getItem(TOKEN_KEY) ?? '');
        const slug = unit === 'BPBD' ? 'bpbd' : 'basecamp';
        setAlertId(`alert-${slug}-${Date.now()}`);
        setTab(unit === 'BPBD' ? 'peringatan' : 'perangkat');
        setKind(unit === 'BPBD' ? 'krb_resident' : 'hiker');
    }, [open, unit]);

    const saveToken = useCallback((value: string) => {
        setToken(value);
        window.sessionStorage.setItem(TOKEN_KEY, value);
    }, []);

    const loadStatus = useCallback(async () => {
        const result = await api<StatusPayload>('/api/v1/gfc/status');
        if (result.ok) {
            setStatus(result.data);
            setStatusError(null);
        } else {
            setStatusError(result.error);
        }
    }, []);

    const loadAlerts = useCallback(async () => {
        const result = await api<{ ok: boolean; alerts: ActiveAlert[] }>(
            `/api/v1/gfc/alerts/active?mode=${encodeURIComponent(mode)}`,
        );
        if (result.ok && result.data?.ok) {
            setAlerts(result.data.alerts);
            setAlertsError(null);
        } else {
            setAlertsError(result.error);
        }
    }, [mode]);

    useEffect(() => {
        if (!open) return;
        void loadStatus();
        void loadAlerts();
    }, [open, loadStatus, loadAlerts]);

    const registerTrip = useCallback(async () => {
        const tripId = randomHex(16);
        const deviceKey = randomHex(16);
        setRegistering(true);
        setRegisterError(null);
        setQr(null);

        const result = await api<{ ok: boolean; booking_token: string; volcano_code: string; epoch_start: number; epoch_end: number }>(
            '/api/v1/gfc/trips/register',
            {
                method: 'POST',
                token,
                body: {
                    trip_id: hexToBytes(tripId),
                    device_key: hexToBytes(deviceKey),
                    epoch_start: epochStart,
                    epoch_end: epochEnd,
                    mode,
                    volcano_code: volcanoCode.trim().toUpperCase(),
                },
            },
        );

        setRegistering(false);
        if (!result.ok || !result.data) {
            setRegisterError(result.error);
            return;
        }

        const payload = {
            v: 1,
            kind: 'hiker',
            api_base_url: window.location.origin,
            trip_id: tripId,
            volcano_code: result.data.volcano_code,
            epoch_start: result.data.epoch_start,
            epoch_end: result.data.epoch_end,
        };
        const dataUrl = await QRCode.toDataURL(JSON.stringify(payload), {
            errorCorrectionLevel: 'M',
            margin: 2,
            width: 360,
            color: { dark: '#0B1120', light: '#FFFFFF' },
        });
        setQr({
            kind: 'hiker',
            payload,
            dataUrl,
            bookingToken: result.data.booking_token,
            deviceKey,
            tripId,
        });
    }, [epochEnd, epochStart, mode, token, volcanoCode]);

    const makeKrbQr = useCallback(async () => {
        const payload = {
            v: 1,
            kind: 'krb_resident',
            api_base_url: window.location.origin,
            trip_id: null,
            volcano_code: volcanoCode.trim().toUpperCase(),
        };
        const dataUrl = await QRCode.toDataURL(JSON.stringify(payload), {
            errorCorrectionLevel: 'M',
            margin: 2,
            width: 360,
            color: { dark: '#0B1120', light: '#FFFFFF' },
        });
        setQr({ kind: 'krb_resident', payload, dataUrl });
    }, [volcanoCode]);

    const issueAlert = useCallback(async () => {
        setIssueError(null);
        setIssueResult(null);
        let publishedAt = Math.floor(Date.now() / 1000);
        if (mode === 'LIVE') {
            const parsed = Date.parse(magmaPublished);
            if (magmaPublished.trim() === '' || Number.isNaN(parsed)) {
                setIssueError('Mode LIVE: isi waktu terbit sesuai laporan MAGMA.');
                return;
            }
            publishedAt = Math.floor(parsed / 1000);
        }
        const body: Record<string, unknown> = {
            alert_id: alertId.trim(),
            volcano_code: alertVolcano.trim().toUpperCase(),
            magma_published_at: publishedAt,
            ttl_secs: ttlSecs,
            zone_ref: zoneRef.trim(),
        };
        if (mode === 'SIMULASI') {
            body.level_text = levelText;
            body.recommendation_text = recommendationText;
        }
        const result = await api<IssueResponse>('/api/v1/gfc/alerts/issue', {
            method: 'POST',
            token,
            body,
        });
        if (!result.ok || !result.data?.ok) {
            setIssueError(result.error);
            return;
        }
        setIssueResult(
            `Peringatan terbit. alert_ref ${result.data.ews_alert_ref ?? '-'} · ${result.data.ews_fragments?.length ?? 0} fragmen · total aktif ${result.data.active_alert_count ?? '-'}.`,
        );
        void loadAlerts();
    }, [alertId, alertVolcano, levelText, loadAlerts, magmaPublished, mode, recommendationText, token, ttlSecs, zoneRef]);

    const verifyAlert = useCallback(
        async (alert: ActiveAlert) => {
            setBusyAlert(alert.alert_id);
            const result = await api<{ ok: boolean; verified?: boolean; error?: string }>('/api/v1/gfc/alerts/verify', {
                method: 'POST',
                body: {
                    signed_alert_json: alert.signed_alert_json,
                    expected_mode: mode,
                    now_unix: Math.floor(Date.now() / 1000),
                },
            });
            setBusyAlert(null);
            setAlertAction((current) => ({
                ...current,
                [alert.alert_id]: result.ok
                    ? result.data?.verified
                        ? 'Tanda tangan valid dan belum kedaluwarsa.'
                        : 'Tanda tangan tidak valid atau kedaluwarsa.'
                    : (result.error ?? 'Verifikasi gagal.'),
            }));
        },
        [mode],
    );

    const loadFragments = useCallback(async (alert: ActiveAlert) => {
        setBusyAlert(alert.alert_id);
        const result = await api<FragmentsPayload>(`/api/v1/gfc/alerts/${encodeURIComponent(alert.alert_id)}/fragments`);
        setBusyAlert(null);
        if (!result.ok || !result.data) {
            setAlertAction((current) => ({ ...current, [alert.alert_id]: result.error ?? 'Fragmen gagal dimuat.' }));
            return;
        }
        setFragments((current) => ({ ...current, [alert.alert_id]: result.data as FragmentsPayload }));
    }, []);

    const reassemble = useCallback(async (alert: ActiveAlert) => {
        const source = fragments[alert.alert_id]?.fragments ?? alert.ews_fragments;
        setBusyAlert(alert.alert_id);
        const result = await api<{ ok: boolean; payload_len?: number; error?: string }>('/api/v1/gfc/ews/reassemble', {
            method: 'POST',
            body: { fragments: source.map(hexToBytes) },
        });
        setBusyAlert(null);
        setAlertAction((current) => ({
            ...current,
            [alert.alert_id]: result.ok
                ? `Payload dirakit ulang: ${result.data?.payload_len ?? 0} byte.`
                : (result.error ?? 'Perakitan gagal.'),
        }));
    }, [fragments]);

    const publishRevocation = useCallback(async () => {
        setRevokeError(null);
        setRevokeResult(null);
        const body: Record<string, unknown> = {
            revoked_device_ids: splitHexList(revokedDevices),
            revoked_trip_ids: splitHexList(revokedTrips),
        };
        if (seqNo.trim() !== '') body.seq_no = Number(seqNo);
        const result = await api<RevocationResponse>('/api/v1/gfc/revocations/publish', {
            method: 'POST',
            token,
            body,
        });
        if (!result.ok || !result.data?.ok) {
            setRevokeError(result.error);
            return;
        }
        setRevokeResult(
            `Daftar pencabutan diterbitkan (seq ${result.data.revocation?.seq_no ?? '-'}), ${result.data.revocation?.revoked_device_ids?.length ?? 0} perangkat dan ${result.data.revocation?.revoked_trip_ids?.length ?? 0} perjalanan.`,
        );
        void loadStatus();
    }, [loadStatus, revokedDevices, revokedTrips, seqNo, token]);

    const formattedMode = useMemo(() => (mode === 'SIMULASI' ? 'SIMULASI' : 'LIVE'), [mode]);
    const tabs = UNIT_TABS[unit] ?? UNIT_TABS.BPBD;

    if (!open) return null;

    return (
        <div className="fixed inset-0 z-50 flex justify-end bg-slate-950/60 backdrop-blur-sm" role="dialog" aria-modal="true">
            <button aria-label="Tutup panel" className="absolute inset-0 cursor-default" onClick={onClose} type="button" />
            <div className="relative flex h-full w-full max-w-3xl flex-col overflow-hidden border-l border-slate-200 bg-white shadow-2xl">
                <header className="flex items-start justify-between gap-3 border-b border-slate-200/80 px-5 py-4">
                    <div>
                        <p className={LABEL}>Panel Operator</p>
                        <h2 className="mt-1 text-lg font-bold tracking-tight text-slate-800">Registrasi, EWS &amp; pencabutan</h2>
                        <p className="mt-1 text-[10px] text-slate-400">
                            Mode server <span className="font-mono text-emerald-700">{formattedMode}</span> (read-only) ·
                            Unit aktif <span className="font-semibold text-slate-600">{unit}</span>. Token admin hanya
                            disimpan di sessionStorage dan tidak pernah masuk ke QR.
                        </p>
                    </div>
                    <button className={GHOST} onClick={onClose} type="button">
                        Tutup
                    </button>
                </header>

                <div className="flex gap-1 border-b border-slate-200/80 px-3 py-2">
                    {tabs.map((value) => (
                        <button
                            className={`rounded-lg px-3 py-1.5 text-[11px] font-bold transition ${
                                tab === value
                                    ? 'bg-emerald-50 text-emerald-800'
                                    : 'text-slate-500 hover:bg-slate-50 hover:text-slate-800'
                            }`}
                            key={value}
                            onClick={() => setTab(value)}
                            type="button"
                        >
                            {TAB_LABELS[value]}
                        </button>
                    ))}
                </div>

                <div className="flex-1 space-y-4 overflow-y-auto px-5 py-4">
                    <section className="rounded-2xl border border-slate-200/80 bg-white p-4">
                        <div className="flex flex-wrap items-end gap-3">
                            <label className="min-w-[220px] flex-1">
                                <span className={LABEL}>Token operator (GFC_ADMIN_TOKEN)</span>
                                <input
                                    autoComplete="off"
                                    className={INPUT}
                                    onChange={(event) => setToken(event.target.value)}
                                    placeholder="Bearer token"
                                    type="password"
                                    value={token}
                                />
                            </label>
                            <button className={PRIMARY} onClick={() => saveToken(token)} type="button">
                                Simpan sesi
                            </button>
                            <button
                                className={GHOST}
                                onClick={() => {
                                    saveToken('');
                                }}
                                type="button"
                            >
                                Hapus
                            </button>
                        </div>
                        <p className="mt-2 text-[10px] text-slate-400">
                            {token.length > 0 ? 'Token tersimpan di tab ini.' : 'Belum ada token; aksi bertanda Bearer akan ditolak.'}
                        </p>
                        <div className="mt-3 flex flex-wrap gap-x-4 gap-y-1 text-[10px] text-slate-500">
                            <span>Backend: {status?.service ?? '—'}</span>
                            <span>Ledger: {status?.persisted_ledger_records ?? '—'} rekaman</span>
                            <span>Alert aktif: {status?.active_signed_alerts ?? '—'}</span>
                            {statusError !== null && <span className="text-rose-800">{statusError}</span>}
                        </div>
                    </section>

                    {tab === 'perangkat' && (
                        <section className="space-y-4">
                            <div className="flex gap-1 rounded-xl bg-slate-100 p-1">
                                <button
                                    className={`flex-1 rounded-lg px-3 py-1.5 text-[11px] font-bold ${
                                        kind === 'hiker' ? 'bg-white text-slate-800 shadow-sm' : 'text-slate-500'
                                    }`}
                                    onClick={() => setKind('hiker')}
                                    type="button"
                                >
                                    Aplikasi Pendaki (hiker)
                                </button>
                                <button
                                    className={`flex-1 rounded-lg px-3 py-1.5 text-[11px] font-bold ${
                                        kind === 'krb_resident' ? 'bg-white text-slate-800 shadow-sm' : 'text-slate-500'
                                    }`}
                                    onClick={() => setKind('krb_resident')}
                                    type="button"
                                >
                                    Masyarakat KRB
                                </button>
                            </div>

                            <div className="grid gap-3 sm:grid-cols-3">
                                <label>
                                    <span className={LABEL}>Kode gunung</span>
                                    <input
                                        className={`${INPUT} font-mono uppercase`}
                                        onChange={(event) => setVolcanoCode(event.target.value)}
                                        value={volcanoCode}
                                    />
                                </label>
                                {kind === 'hiker' && (
                                    <>
                                        <label>
                                            <span className={LABEL}>Epoch mulai (slot 15 mnt)</span>
                                            <input
                                                className={`${INPUT} font-mono`}
                                                onChange={(event) => setEpochStart(Number(event.target.value))}
                                                type="number"
                                                value={epochStart}
                                            />
                                        </label>
                                        <label>
                                            <span className={LABEL}>Epoch selesai</span>
                                            <input
                                                className={`${INPUT} font-mono`}
                                                onChange={(event) => setEpochEnd(Number(event.target.value))}
                                                type="number"
                                                value={epochEnd}
                                            />
                                        </label>
                                    </>
                                )}
                            </div>

                            {kind === 'hiker' ? (
                                <div className="flex flex-wrap items-center gap-3">
                                    <button
                                        className={PRIMARY}
                                        disabled={registering || token.length === 0}
                                        onClick={registerTrip}
                                        type="button"
                                    >
                                        {registering ? 'Mendaftarkan…' : 'Daftarkan perjalanan & buat QR'}
                                    </button>
                                    <span className="text-[10px] text-slate-400">
                                        Memanggil <span className="font-mono">POST /api/v1/gfc/trips/register</span> (Bearer).
                                    </span>
                                </div>
                            ) : (
                                <div className="flex flex-wrap items-center gap-3">
                                    <button className={PRIMARY} onClick={makeKrbQr} type="button">
                                        Buat QR Code Aktivasi Warga KRB
                                    </button>
                                    <span className="text-[10px] text-slate-400">
                                        Tanpa <span className="font-mono">trip_id</span>; aktivasi hanya lewat operator.
                                    </span>
                                </div>
                            )}

                            {registerError !== null && (
                                <p className="rounded-xl border border-rose-200/70 bg-rose-50/60 p-3 text-[11px] text-rose-900">
                                    {registerError}
                                </p>
                            )}

                            {qr !== null && (
                                <div className="grid gap-4 rounded-2xl border border-slate-200/80 bg-white p-4 sm:grid-cols-[auto_minmax(0,1fr)]">
                                    <div className="text-center">
                                        <span
                                            className={`inline-block rounded-full px-2.5 py-1 text-[9px] font-bold uppercase tracking-wider ${
                                                qr.kind === 'hiker'
                                                    ? 'bg-emerald-50 text-emerald-800'
                                                    : 'bg-sky-50 text-sky-800'
                                            }`}
                                        >
                                            {qr.kind === 'hiker'
                                                ? 'Untuk Aplikasi Pendaki'
                                                : 'Untuk Aplikasi Masyarakat KRB'}
                                        </span>
                                        <img
                                            alt="QR Code aktivasi"
                                            className="mx-auto mt-3 h-48 w-48 rounded-xl bg-white p-1"
                                            src={qr.dataUrl}
                                        />
                                    </div>
                                    <div className="space-y-2 text-[10px] text-slate-500">
                                        <p className="text-[11px] font-bold text-slate-700">
                                            QR aktivasi {qr.kind === 'hiker' ? 'pendaki' : 'masyarakat KRB'}
                                        </p>
                                        {qr.tripId !== undefined && (
                                            <p>
                                                trip_id <span className="font-mono text-slate-800">{qr.tripId}</span>
                                            </p>
                                        )}
                                        {qr.bookingToken !== undefined && (
                                            <p>
                                                booking_token{' '}
                                                <span className="break-all font-mono text-slate-800">{qr.bookingToken}</span>
                                            </p>
                                        )}
                                        {qr.deviceKey !== undefined && (
                                            <p>
                                                device_key{' '}
                                                <span className="break-all font-mono text-slate-800">{qr.deviceKey}</span>
                                            </p>
                                        )}
                                        <p>Token admin dan kunci privat tidak pernah ditulis ke QR.</p>
                                        <details>
                                            <summary className="cursor-pointer font-bold text-slate-600">Isi payload QR</summary>
                                            <pre className="mt-2 overflow-x-auto rounded-lg bg-slate-50 p-2 font-mono text-[9px] leading-4 text-slate-600">
                                                {JSON.stringify(qr.payload, null, 2)}
                                            </pre>
                                        </details>
                                    </div>
                                </div>
                            )}
                        </section>
                    )}

                    {tab === 'peringatan' && (
                        <section className="space-y-4">
                            <div className="grid gap-3 sm:grid-cols-2">
                                <label>
                                    <span className={LABEL}>alert_id</span>
                                    <input
                                        className={`${INPUT} font-mono`}
                                        onChange={(event) => setAlertId(event.target.value)}
                                        value={alertId}
                                    />
                                </label>
                                <label>
                                    <span className={LABEL}>Kode gunung</span>
                                    <input
                                        className={`${INPUT} font-mono uppercase`}
                                        onChange={(event) => setAlertVolcano(event.target.value)}
                                        value={alertVolcano}
                                    />
                                </label>
                                <label>
                                    <span className={LABEL}>TTL (detik)</span>
                                    <input
                                        className={`${INPUT} font-mono`}
                                        onChange={(event) => setTtlSecs(Number(event.target.value))}
                                        type="number"
                                        value={ttlSecs}
                                    />
                                </label>
                                <label>
                                    <span className={LABEL}>zone_ref</span>
                                    <input
                                        className={`${INPUT} font-mono`}
                                        onChange={(event) => setZoneRef(event.target.value)}
                                        value={zoneRef}
                                    />
                                </label>
                                {mode === 'LIVE' && (
                                    <label className="sm:col-span-2">
                                        <span className={LABEL}>
                                            Waktu terbit MAGMA (wajib, salin dari laporan; zona waktu perangkat ini)
                                        </span>
                                        <input
                                            className={`${INPUT} font-mono`}
                                            onChange={(event) => setMagmaPublished(event.target.value)}
                                            type="datetime-local"
                                            value={magmaPublished}
                                        />
                                    </label>
                                )}
                                {mode === 'SIMULASI' && (
                                    <>
                                        <label>
                                            <span className={LABEL}>level_text (SIMULASI)</span>
                                            <input
                                                className={INPUT}
                                                onChange={(event) => setLevelText(event.target.value)}
                                                value={levelText}
                                            />
                                        </label>
                                        <label className="sm:col-span-2">
                                            <span className={LABEL}>recommendation_text (SIMULASI)</span>
                                            <textarea
                                                className={`${INPUT} min-h-20`}
                                                onChange={(event) => setRecommendationText(event.target.value)}
                                                value={recommendationText}
                                            />
                                        </label>
                                    </>
                                )}
                            </div>
                            {mode === 'LIVE' && (
                                <p className="rounded-xl border border-amber-200/70 bg-amber-50/60 p-3 text-[10px] text-amber-900">
                                    Mode LIVE: teks level dan rekomendasi diambil server dari MAGMA apa adanya. Form ini tidak
                                    mengirim teks.
                                </p>
                            )}
                            <button
                                className={PRIMARY}
                                disabled={token.length === 0 || (mode === 'LIVE' && magmaPublished.trim() === '')}
                                onClick={issueAlert}
                                type="button"
                            >
                                Terbitkan peringatan (Bearer)
                            </button>
                            {issueResult !== null && (
                                <p className="rounded-xl border border-emerald-200 bg-emerald-50 p-3 text-[11px] text-emerald-800">
                                    {issueResult}
                                </p>
                            )}
                            {issueError !== null && (
                                <p className="rounded-xl border border-rose-200/70 bg-rose-50/60 p-3 text-[11px] text-rose-900">
                                    {issueError}
                                </p>
                            )}

                            <div className="flex items-center justify-between">
                                <p className={LABEL}>Peringatan aktif ({alerts.length})</p>
                                <button className={GHOST} onClick={() => void loadAlerts()} type="button">
                                    Muat ulang
                                </button>
                            </div>
                            {alertsError !== null && <p className="text-[10px] text-rose-800">{alertsError}</p>}
                            <div className="space-y-2">
                                {alerts.map((alert) => (
                                    <article className="rounded-xl border border-slate-200/80 bg-white p-3" key={alert.alert_id}>
                                        <div className="flex flex-wrap items-baseline justify-between gap-2">
                                            <p className="text-[11px] font-bold text-slate-700">{alert.alert_id}</p>
                                            <p className="font-mono text-[9px] uppercase text-slate-400">
                                                {alert.volcano_code} · {alert.level_text}
                                            </p>
                                        </div>
                                        <p className="mt-1 text-[10px] text-slate-500">{alert.recommendation_text}</p>
                                        <p className="mt-1 font-mono text-[9px] text-slate-400">
                                            {alert.source} · {alert.ews_fragments.length} fragmen · berakhir{' '}
                                            {new Date(alert.expires_at * 1000).toLocaleString('id-ID')}
                                        </p>
                                        <div className="mt-2 flex flex-wrap gap-2">
                                            <button
                                                className={GHOST}
                                                disabled={busyAlert === alert.alert_id}
                                                onClick={() => void verifyAlert(alert)}
                                                type="button"
                                            >
                                                Verifikasi
                                            </button>
                                            <button
                                                className={GHOST}
                                                disabled={busyAlert === alert.alert_id}
                                                onClick={() => void loadFragments(alert)}
                                                type="button"
                                            >
                                                Fragmen
                                            </button>
                                            <button
                                                className={GHOST}
                                                disabled={busyAlert === alert.alert_id}
                                                onClick={() => void reassemble(alert)}
                                                type="button"
                                            >
                                                Rakit ulang
                                            </button>
                                        </div>
                                        {alertAction[alert.alert_id] !== undefined && (
                                            <p className="mt-2 text-[10px] text-slate-600">{alertAction[alert.alert_id]}</p>
                                        )}
                                        {fragments[alert.alert_id] !== undefined && (
                                            <div className="mt-2 rounded-lg bg-slate-50 p-2 font-mono text-[9px] leading-4 text-slate-500">
                                                <p>payload {fragments[alert.alert_id].ews_payload_hex}</p>
                                                <p>alert_ref {fragments[alert.alert_id].ews_alert_ref}</p>
                                                <p className="break-all">{fragments[alert.alert_id].fragments.join(' ')}</p>
                                            </div>
                                        )}
                                    </article>
                                ))}
                                {alerts.length === 0 && alertsError === null && (
                                    <p className="text-[10px] text-slate-400">Tidak ada peringatan aktif untuk mode ini.</p>
                                )}
                            </div>
                        </section>
                    )}

                    {tab === 'pencabutan' && (
                        <section className="space-y-3">
                            <div className="grid gap-3 sm:grid-cols-2">
                                <label>
                                    <span className={LABEL}>revoked_device_ids (hex, pisahkan spasi)</span>
                                    <textarea
                                        className={`${INPUT} min-h-24 font-mono`}
                                        onChange={(event) => setRevokedDevices(event.target.value)}
                                        placeholder="32 karakter hex per perangkat"
                                        value={revokedDevices}
                                    />
                                </label>
                                <label>
                                    <span className={LABEL}>revoked_trip_ids (hex)</span>
                                    <textarea
                                        className={`${INPUT} min-h-24 font-mono`}
                                        onChange={(event) => setRevokedTrips(event.target.value)}
                                        placeholder="32 karakter hex per perjalanan"
                                        value={revokedTrips}
                                    />
                                </label>
                                <label>
                                    <span className={LABEL}>seq_no (opsional)</span>
                                    <input
                                        className={`${INPUT} font-mono`}
                                        onChange={(event) => setSeqNo(event.target.value)}
                                        placeholder="otomatis"
                                        value={seqNo}
                                    />
                                </label>
                            </div>
                            <button
                                className={PRIMARY}
                                disabled={token.length === 0}
                                onClick={publishRevocation}
                                type="button"
                            >
                                Terbitkan pencabutan (Bearer)
                            </button>
                            {revokeResult !== null && (
                                <p className="rounded-xl border border-emerald-200 bg-emerald-50 p-3 text-[11px] text-emerald-800">
                                    {revokeResult}
                                </p>
                            )}
                            {revokeError !== null && (
                                <p className="rounded-xl border border-rose-200/70 bg-rose-50/60 p-3 text-[11px] text-rose-900">
                                    {revokeError}
                                </p>
                            )}
                            <p className="text-[10px] text-slate-400">
                                Daftar bersifat kumulatif dan bertanda tangan kunci akar; server menolak seq yang tidak lebih besar
                                dari versi terakhir.
                            </p>
                        </section>
                    )}
                </div>
            </div>
        </div>
    );
}
