export type Mode = 'LIVE' | 'SIMULASI';

/** Props shared by every Inertia page through `HandleInertiaRequests`. */
export type SharedProps = {
    name: string;
    status?: string | null;
};

/**
 * One volcano as the backend reports it. Texts come from MAGMA byte-for-byte;
 * `recommendationText` is null when the source has no published recommendation.
 *
 * ADR-0004 §3.1–3.2: `levelDate` is the level's "tanggal berlaku" from
 * `status-date`; `recommendationPublished` is the VAR's own "tanggal terbit".
 * They are independent facts and may differ.
 */
export type VolcanoSummary = {
    code: string | null;
    name: string;
    latitude: number | null;
    longitude: number | null;
    /** Official level magnitude 1–4, `null` when the source states none. */
    levelRank: number | null;
    levelText: string | null;
    /** "Tanggal berlaku" for the level, from `status-date`, verbatim. */
    levelDate: string | null;
    recommendationText: string | null;
    /** Publication kind, e.g. `VAR`. */
    recommendationKind?: string | null;
    /** "Tanggal terbit" of the recommendation publication, verbatim. */
    recommendationPublished: string | null;
    /** Report number (`noticenumber`) of that publication. */
    recommendationNoticeNumber: string | null;
    /** `volcano/list` disagrees with `status-date`; show "perlu verifikasi". */
    needsVerification?: boolean;
};

/** One `<entry>` of the public CAP feed, kept as published. */
export type CapEntry = {
    id: string;
    kind: string;
    title: string | null;
    /** Event timestamp with the source's own offset, shown verbatim. */
    updated: string | null;
    summary: string | null;
    link: string | null;
};

/** Attribution block that accompanies every MAGMA value. */
export type Attribution = {
    fetchedAt: number | null;
    ageSecs: number | null;
    stale: boolean;
    warning: string | null;
};

export type CapFeed = Attribution & {
    updated: string | null;
    entries: CapEntry[];
};

/**
 * Latest CAP VEN alert exactly as published. `instruction` is the official
 * recommendation and `zones` holds its hazard polygons; neither is a KRB level.
 */
export type VenAlert = Attribution & {
    identifier: string;
    headline: string | null;
    sent: string | null;
    effective: string | null;
    expires: string | null;
    alertLevel: string | null;
    instruction: string | null;
    description: string | null;
    web: string | null;
    senderName: string | null;
    areas: Array<{ description: string | null; polygons: number }>;
    zones: {
        type: string;
        features: Array<{
            type: string;
            properties: { area?: string | null } | null;
            geometry: { type: string; coordinates: unknown };
        }>;
    };
};

/** `GET /api/v1/gfc/audit/log` as the backend returns it. */
export type AuditLog = {
    ok: boolean;
    entries: Array<{
        seq: number;
        prev_hash: string | number[];
        entry_hash: string | number[];
        entry?: unknown;
        created_at?: string | null;
    }>;
    signed_tree_head: {
        tree_size: number;
        head_hash: string | number[];
        signed_at: number;
        signature: string | number[];
    };
    chain_valid: boolean;
    revocation: {
        seq_no: number;
        revoked_device_ids: unknown[];
        revoked_trip_ids: unknown[];
    } | null;
    rejection_counts: Record<string, Record<string, number>>;
    server_time: number;
};

/**
 * `POST /api/v1/gfc/headcount` as the backend returns it. Counts come from
 * `presence_current` for the requested mode; there are no synthetic hikers.
 * `waypoints` is still required by the shared request shape, but the headcount
 * handler does not read it.
 */
export type Headcount = {
    ok: boolean;
    zone_id: string;
    mode: Mode;
    total_inside: number;
    sos_count: number;
    stationary_count: number;
    off_trail_count: number;
    recommendation_text: string;
    needs_manual_verification: boolean;
    attribution: {
        volcano_code?: string;
        source?: string;
        watermark?: string;
        synthetic_zone?: boolean;
    };
};

/**
 * One trip in the Posko SAR list. Rendered from server props once the backend
 * computes the ledger heuristic; the frontend never invents a responder.
 */
export type Responder = {
    trip_id_hex: string;
    priority: 'P1' | 'P2' | 'P3';
    reason: string;
    last_seen: number | null;
    /** Beacon battery level 0..7, or null when the packet carried none. */
    battery_level: number | null;
    sos: boolean;
    off_trail: boolean;
    moving: boolean;
};
