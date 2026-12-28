create table request_log (id uuid primary key, method text not null, path text not null, status int, duration_ms bigint, client_ip text, created_at timestamptz not null default now());
create table error_log (id bigint generated always as identity primary key, request_id uuid, code text not null, detail text not null, created_at timestamptz not null default now());
create table security_log (id bigint generated always as identity primary key, kind text not null, client_ip text, detail text not null default '', created_at timestamptz not null default now());
create table email_log (id bigint generated always as identity primary key, recipient text not null, subject text not null, status text not null, created_at timestamptz not null default now());
create table crash_log (id bigint generated always as identity primary key, detail text not null, created_at timestamptz not null default now());
