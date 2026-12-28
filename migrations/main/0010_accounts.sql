create table device_otp (
    id bigint generated always as identity primary key,
    user_id bigint not null references users,
    device_id bigint not null references devices on delete cascade,
    purpose text not null check (purpose in ('login', 'password_reset')),
    code_hash text,
    failures int not null default 0,
    max_attempts int not null,
    expires_at timestamptz not null,
    used_at timestamptz,
    created_at timestamptz not null default now()
);
create index device_otp_device on device_otp (device_id, created_at desc);
create index device_otp_user on device_otp (user_id, created_at desc);
create table trusted_devices (
    device_id bigint primary key references devices on delete cascade,
    trusted_at timestamptz not null default now()
);
create table social_identities (
    provider text not null,
    subject text not null,
    user_id bigint not null references users on delete cascade,
    email text,
    created_at timestamptz not null default now(),
    primary key (provider, subject)
);
create index social_identities_user on social_identities (user_id);
