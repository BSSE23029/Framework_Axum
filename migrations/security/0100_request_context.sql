alter table request_log
    add column user_id bigint,
    add column tenant_id bigint,
    add column payload jsonb;
