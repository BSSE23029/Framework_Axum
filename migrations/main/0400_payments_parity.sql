-- Refunds, saved gateway profiles, recurring subscriptions, plan limits and renewal claims.
-- Same rule as 0040: no foreign keys to main-only tables, so it runs in tenant databases too.

alter table payment_plans
    add column recurring text check (recurring in ('month', 'year')),
    add column services jsonb not null default '{}',
    add column stripe_product_id text,
    add column stripe_price_id text;

alter table payment_methods
    add column customer_ref text,
    add column method_ref text;

alter table subscriptions
    add column method_id bigint references payment_methods,
    add column next_plan_id bigint references payment_plans;

alter table transactions
    drop constraint transactions_status_check,
    add constraint transactions_status_check check (status in
        ('pending', 'paid', 'failed', 'refund_pending', 'partially_refunded', 'refunded')),
    add column payment_id text,
    add column payment_type text,
    add column method_id bigint references payment_methods,
    add column replaces_subscription_id bigint references subscriptions,
    add column inquired_at timestamptz;

-- One saved-card charge in flight per plan: an unanswered gateway call blocks a second charge.
create unique index transactions_charging on transactions (tenant_id, user_id, plan_id)
    where status = 'pending' and method_id is not null;

create table refunds (
    id bigint generated always as identity primary key,
    tenant_id bigint not null,
    transaction_id bigint not null references transactions,
    amount_cents bigint not null check (amount_cents > 0),
    status text not null default 'pending' check (status in ('pending', 'succeeded', 'failed')),
    reason text,
    refunded_by bigint not null,
    created_at timestamptz not null default now()
);
create unique index refunds_in_flight on refunds (transaction_id) where status = 'pending';

-- A free plan is taken once.
create table free_claims (
    tenant_id bigint not null,
    user_id bigint not null,
    plan_id bigint not null references payment_plans,
    created_at timestamptz not null default now(),
    primary key (tenant_id, user_id, plan_id)
);

create table service_usage (
    id bigint generated always as identity primary key,
    tenant_id bigint not null,
    user_id bigint not null,
    subscription_id bigint not null references subscriptions,
    service text not null,
    credits bigint not null default 0,
    created_at timestamptz not null default now()
);
create index service_usage_period on service_usage (subscription_id, service, created_at);

-- One row per subscription period, so two ticks or two servers cannot charge it twice.
create table renewals (
    tenant_id bigint not null,
    subscription_id bigint not null references subscriptions,
    period_end timestamptz not null,
    reference text not null,
    attempts int not null default 1,
    state text not null default 'charging' check (state in ('charging', 'paid', 'failed')),
    next_try_at timestamptz,
    primary key (subscription_id, period_end)
);

create table gateway_customers (
    tenant_id bigint not null,
    user_id bigint not null,
    gateway text not null,
    customer_ref text not null,
    primary key (tenant_id, user_id, gateway)
);

-- Main database: links a gateway-billed subscription to its tenant and user for webhooks.
create table gateway_subscriptions (
    id bigint generated always as identity primary key,
    tenant_id bigint not null,
    user_id bigint not null,
    plan_id bigint not null,
    gateway text not null,
    gateway_ref text unique,
    ended boolean not null default false,
    created_at timestamptz not null default now()
);
create unique index gateway_subscriptions_live on gateway_subscriptions (tenant_id, user_id, plan_id, gateway)
    where not ended;

insert into permissions (name, group_name) values
    ('payments.refunds.write', 'payments'), ('payments.services.use', 'payments')
on conflict (name) do nothing;

insert into role_permissions (role_id, permission_id)
select r.id, p.id from roles r, permissions p
where r.name = 'admin' and p.name in ('payments.refunds.write', 'payments.services.use')
on conflict do nothing;
