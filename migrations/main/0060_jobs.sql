create table if not exists ops_alert_throttle (
    kind text primary key,
    sent_at timestamptz not null default now()
);

create table if not exists backup_runs (
    id bigint generated always as identity primary key,
    target text not null,
    storage text not null,
    object_key text not null,
    status text not null check (status in ('ok', 'failed')),
    bytes bigint not null default 0,
    error text,
    created_at timestamptz not null default now()
);
