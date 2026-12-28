-- SpecAttributes: custom [{label, value}] pairs on a role, department or designation.
alter table roles add column attributes jsonb not null default '[]';
alter table departments add column attributes jsonb not null default '[]';
alter table designations add column attributes jsonb not null default '[]';

-- Per-assignment changes to what the role gives: `allowed` adds a permission, `not allowed` takes it away.
create table user_role_permissions (
    user_role_id bigint not null references user_roles on delete cascade,
    permission_id bigint not null references permissions on delete cascade,
    allowed boolean not null,
    primary key (user_role_id, permission_id)
);

-- Sign-up codes: there is no user or device row yet, so they are keyed by address and device id.
create table signup_codes (
    id bigint generated always as identity primary key,
    email text not null,
    device_uid text not null,
    code_hash text not null,
    failures int not null default 0,
    expires_at timestamptz not null,
    used_at timestamptz,
    created_at timestamptz not null default now()
);
create index signup_codes_email on signup_codes (email, created_at desc);
