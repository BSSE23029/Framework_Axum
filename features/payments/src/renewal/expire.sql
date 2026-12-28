update subscriptions s set status = 'expired', auto_renew = false
where s.status = 'active' and s.expires_at <= now() - interval '2 days'
    and not exists (select 1 from renewals r
        where r.subscription_id = s.id and r.period_end = s.expires_at and r.state = 'charging')
returning s.id, s.tenant_id
