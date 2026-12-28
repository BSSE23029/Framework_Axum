select channel, enabled from notification_preferences where tenant_id = $1 and user_id = $2 order by channel
