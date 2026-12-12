pub fn decode_model(tool: &str, data: &V) -> Response {
    let mut value = match tool {
        "avatars_update_photo" => model::<appwrite_console::models::Account>(data)?,
        "activities_get_event" => model::<appwrite_console::models::ActivityEvent>(data)?,
        "activities_list_events" => model::<appwrite_console::models::ActivityEventList>(data)?,
        "organizations_confirm_addon_payment"
        | "organizations_create_baa_addon"
        | "organizations_create_premium_geo_db_addon"
        | "organizations_create_sso_addon"
        | "organizations_get_addon"
        | "projects_confirm_addon_payment"
        | "projects_create_ldap_addon"
        | "projects_create_premium_geo_db_addon"
        | "projects_create_sso_addon"
        | "projects_get_addon" => model::<appwrite_console::models::Addon>(data)?,
        "organizations_list_addons" | "projects_list_addons" => {
            model::<appwrite_console::models::AddonList>(data)?
        }
        "organizations_get_addon_price" | "projects_get_addon_price" => {
            model::<appwrite_console::models::AddonPrice>(data)?
        }
        "affiliates_create_link" | "affiliates_get_link" => {
            model::<appwrite_console::models::AffiliateLink>(data)?
        }
        "affiliates_list_links" => model::<appwrite_console::models::AffiliateLinkList>(data)?,
        "affiliates_list_referrals" => {
            model::<appwrite_console::models::AffiliateReferralList>(data)?
        }
        "affiliates_update_reward" => model::<appwrite_console::models::AffiliateReward>(data)?,
        "affiliates_list_rewards" => model::<appwrite_console::models::AffiliateRewardList>(data)?,
        "organizations_get_aggregation" => {
            model::<appwrite_console::models::AggregationTeam>(data)?
        }
        "organizations_list_aggregations" => {
            model::<appwrite_console::models::AggregationTeamList>(data)?
        }
        "alerts_get"
        | "alerts_update"
        | "organizations_get_alert"
        | "organizations_update_alert" => model::<appwrite_console::models::Alert>(data)?,
        "alerts_list" | "organizations_list_alerts" => {
            model::<appwrite_console::models::AlertList>(data)?
        }
        "analytics_create_annotation"
        | "analytics_get_annotation"
        | "analytics_update_annotation" => {
            model::<appwrite_console::models::AnalyticsAnnotation>(data)?
        }
        "analytics_list_annotations" => {
            model::<appwrite_console::models::AnalyticsAnnotationList>(data)?
        }
        "analytics_create_goal" | "analytics_get_goal" | "analytics_update_goal" => {
            model::<appwrite_console::models::AnalyticsGoal>(data)?
        }
        "analytics_list_goals" => model::<appwrite_console::models::AnalyticsGoalList>(data)?,
        "analytics_list_metrics" => model::<appwrite_console::models::AnalyticsMetricList>(data)?,
        "analytics_create_property" | "analytics_get_property" | "analytics_update_property" => {
            model::<appwrite_console::models::AnalyticsProperty>(data)?
        }
        "analytics_list_properties" => {
            model::<appwrite_console::models::AnalyticsPropertyList>(data)?
        }
        "apps_create" | "apps_get" | "apps_update" | "apps_update_labels" | "apps_update_team" => {
            model::<appwrite_console::models::App>(data)?
        }
        "apps_get_installation"
        | "organization_create_installation"
        | "organization_get_installation"
        | "organization_update_installation"
        | "teams_create_installation"
        | "teams_get_installation"
        | "teams_update_installation" => model::<appwrite_console::models::AppInstallation>(data)?,
        "apps_list_installations"
        | "organization_list_installations"
        | "teams_list_installations" => {
            model::<appwrite_console::models::AppInstallationList>(data)?
        }
        "apps_create_key" | "apps_get_key" => model::<appwrite_console::models::AppKey>(data)?,
        "apps_list_keys" => model::<appwrite_console::models::AppKeyList>(data)?,
        "apps_list_installation_scopes" | "apps_list_o_auth2_scopes" => {
            model::<appwrite_console::models::AppScopeList>(data)?
        }
        "apps_get_secret" => model::<appwrite_console::models::AppSecret>(data)?,
        "apps_list_secrets" => model::<appwrite_console::models::AppSecretList>(data)?,
        "apps_create_secret" => model::<appwrite_console::models::AppSecretPlaintext>(data)?,
        "apps_list" => model::<appwrite_console::models::AppsList>(data)?,
        "databases_create_big_int_attribute" | "databases_update_big_int_attribute" => {
            model::<appwrite_console::models::AttributeBigint>(data)?
        }
        "databases_create_boolean_attribute" | "databases_update_boolean_attribute" => {
            model::<appwrite_console::models::AttributeBoolean>(data)?
        }
        "databases_create_datetime_attribute" | "databases_update_datetime_attribute" => {
            model::<appwrite_console::models::AttributeDatetime>(data)?
        }
        "databases_create_email_attribute" | "databases_update_email_attribute" => {
            model::<appwrite_console::models::AttributeEmail>(data)?
        }
        "databases_create_enum_attribute" | "databases_update_enum_attribute" => {
            model::<appwrite_console::models::AttributeEnum>(data)?
        }
        "databases_create_float_attribute" | "databases_update_float_attribute" => {
            model::<appwrite_console::models::AttributeFloat>(data)?
        }
        "databases_create_integer_attribute" | "databases_update_integer_attribute" => {
            model::<appwrite_console::models::AttributeInteger>(data)?
        }
        "databases_create_ip_attribute" | "databases_update_ip_attribute" => {
            model::<appwrite_console::models::AttributeIp>(data)?
        }
        "databases_create_line_attribute" | "databases_update_line_attribute" => {
            model::<appwrite_console::models::AttributeLine>(data)?
        }
        "databases_list_attributes" => model::<appwrite_console::models::AttributeList>(data)?,
        "databases_create_longtext_attribute" | "databases_update_longtext_attribute" => {
            model::<appwrite_console::models::AttributeLongtext>(data)?
        }
        "databases_create_mediumtext_attribute" | "databases_update_mediumtext_attribute" => {
            model::<appwrite_console::models::AttributeMediumtext>(data)?
        }
        "databases_create_point_attribute" | "databases_update_point_attribute" => {
            model::<appwrite_console::models::AttributePoint>(data)?
        }
        "databases_create_polygon_attribute" | "databases_update_polygon_attribute" => {
            model::<appwrite_console::models::AttributePolygon>(data)?
        }
        "databases_create_relationship_attribute" | "databases_update_relationship_attribute" => {
            model::<appwrite_console::models::AttributeRelationship>(data)?
        }
        "databases_create_string_attribute" | "databases_update_string_attribute" => {
            model::<appwrite_console::models::AttributeString>(data)?
        }
        "databases_create_text_attribute" | "databases_update_text_attribute" => {
            model::<appwrite_console::models::AttributeText>(data)?
        }
        "databases_create_url_attribute" | "databases_update_url_attribute" => {
            model::<appwrite_console::models::AttributeUrl>(data)?
        }
        "databases_create_varchar_attribute" | "databases_update_varchar_attribute" => {
            model::<appwrite_console::models::AttributeVarchar>(data)?
        }
        "backups_create_archive" | "backups_get_archive" => {
            model::<appwrite_console::models::BackupArchive>(data)?
        }
        "backups_list_archives" => model::<appwrite_console::models::BackupArchiveList>(data)?,
        "backups_create_policy"
        | "backups_get_policy"
        | "backups_update_policy"
        | "mongo_create_backup_policy"
        | "mongo_get_backup_policy"
        | "mongo_update_backup_policy"
        | "mysql_create_backup_policy"
        | "mysql_get_backup_policy"
        | "mysql_update_backup_policy"
        | "postgresql_create_backup_policy"
        | "postgresql_get_backup_policy"
        | "postgresql_update_backup_policy" => {
            model::<appwrite_console::models::BackupPolicy>(data)?
        }
        "backups_list_policies"
        | "mongo_list_backup_policies"
        | "mysql_list_backup_policies"
        | "postgresql_list_backup_policies" => {
            model::<appwrite_console::models::BackupPolicyList>(data)?
        }
        "backups_create_restoration" | "backups_get_restoration" => {
            model::<appwrite_console::models::BackupRestoration>(data)?
        }
        "backups_list_restorations" => {
            model::<appwrite_console::models::BackupRestorationList>(data)?
        }
        "account_create_billing_address"
        | "account_get_billing_address"
        | "account_update_billing_address"
        | "organizations_get_billing_address" => {
            model::<appwrite_console::models::BillingAddress>(data)?
        }
        "account_list_billing_addresses" => {
            model::<appwrite_console::models::BillingAddressList>(data)?
        }
        "console_get_plan" | "organizations_get_plan" => {
            model::<appwrite_console::models::BillingPlan>(data)?
        }
        "console_get_plans" => model::<appwrite_console::models::BillingPlanList>(data)?,
        "vcs_list_repository_branches" => model::<appwrite_console::models::BranchList>(data)?,
        "storage_create_bucket" | "storage_get_bucket" | "storage_update_bucket" => {
            model::<appwrite_console::models::Bucket>(data)?
        }
        "storage_list_buckets" => model::<appwrite_console::models::BucketList>(data)?,
        "console_get_campaign" => model::<appwrite_console::models::Campaign>(data)?,
        "databases_create_collection"
        | "databases_get_collection"
        | "databases_update_collection"
        | "documents_db_create_collection"
        | "documents_db_get_collection"
        | "documents_db_update_collection" => model::<appwrite_console::models::Collection>(data)?,
        "databases_list_collections" | "documents_db_list_collections" => {
            model::<appwrite_console::models::CollectionList>(data)?
        }
        "tables_db_create_big_int_column" | "tables_db_update_big_int_column" => {
            model::<appwrite_console::models::ColumnBigint>(data)?
        }
        "tables_db_create_boolean_column" | "tables_db_update_boolean_column" => {
            model::<appwrite_console::models::ColumnBoolean>(data)?
        }
        "tables_db_create_datetime_column" | "tables_db_update_datetime_column" => {
            model::<appwrite_console::models::ColumnDatetime>(data)?
        }
        "tables_db_create_email_column" | "tables_db_update_email_column" => {
            model::<appwrite_console::models::ColumnEmail>(data)?
        }
        "tables_db_create_enum_column" | "tables_db_update_enum_column" => {
            model::<appwrite_console::models::ColumnEnum>(data)?
        }
        "tables_db_create_float_column" | "tables_db_update_float_column" => {
            model::<appwrite_console::models::ColumnFloat>(data)?
        }
        "tables_db_create_index" | "tables_db_get_index" => {
            model::<appwrite_console::models::ColumnIndex>(data)?
        }
        "console_suggest_indexes" | "tables_db_list_indexes" => {
            model::<appwrite_console::models::ColumnIndexList>(data)?
        }
        "tables_db_create_integer_column" | "tables_db_update_integer_column" => {
            model::<appwrite_console::models::ColumnInteger>(data)?
        }
        "tables_db_create_ip_column" | "tables_db_update_ip_column" => {
            model::<appwrite_console::models::ColumnIp>(data)?
        }
        "tables_db_create_line_column" | "tables_db_update_line_column" => {
            model::<appwrite_console::models::ColumnLine>(data)?
        }
        "console_suggest_columns" | "tables_db_list_columns" => {
            model::<appwrite_console::models::ColumnList>(data)?
        }
        "tables_db_create_longtext_column" | "tables_db_update_longtext_column" => {
            model::<appwrite_console::models::ColumnLongtext>(data)?
        }
        "tables_db_create_mediumtext_column" | "tables_db_update_mediumtext_column" => {
            model::<appwrite_console::models::ColumnMediumtext>(data)?
        }
        "tables_db_create_point_column" | "tables_db_update_point_column" => {
            model::<appwrite_console::models::ColumnPoint>(data)?
        }
        "tables_db_create_polygon_column" | "tables_db_update_polygon_column" => {
            model::<appwrite_console::models::ColumnPolygon>(data)?
        }
        "tables_db_create_relationship_column" | "tables_db_update_relationship_column" => {
            model::<appwrite_console::models::ColumnRelationship>(data)?
        }
        "tables_db_create_string_column" | "tables_db_update_string_column" => {
            model::<appwrite_console::models::ColumnString>(data)?
        }
        "tables_db_create_text_column" | "tables_db_update_text_column" => {
            model::<appwrite_console::models::ColumnText>(data)?
        }
        "tables_db_create_url_column" | "tables_db_update_url_column" => {
            model::<appwrite_console::models::ColumnUrl>(data)?
        }
        "tables_db_create_varchar_column" | "tables_db_update_varchar_column" => {
            model::<appwrite_console::models::ColumnVarchar>(data)?
        }
        "console_list_organization_scopes" | "console_list_project_scopes" => {
            model::<appwrite_console::models::ConsoleKeyScopeList>(data)?
        }
        "console_list_o_auth2_providers" => {
            model::<appwrite_console::models::ConsoleOAuth2ProviderList>(data)?
        }
        "console_list_regions" | "organizations_list_regions" => {
            model::<appwrite_console::models::ConsoleRegionList>(data)?
        }
        "console_variables" => model::<appwrite_console::models::ConsoleVariables>(data)?,
        "locale_list_continents" => model::<appwrite_console::models::ContinentList>(data)?,
        "locale_list_countries" | "locale_list_countries_eu" => {
            model::<appwrite_console::models::CountryList>(data)?
        }
        "account_get_coupon" | "console_get_coupon" => {
            model::<appwrite_console::models::Coupon>(data)?
        }
        "account_create_reward" | "organizations_add_credit" | "organizations_get_credit" => {
            model::<appwrite_console::models::Credit>(data)?
        }
        "organizations_get_available_credits" => {
            model::<appwrite_console::models::CreditAvailable>(data)?
        }
        "organizations_list_credits" => model::<appwrite_console::models::CreditList>(data)?,
        "locale_list_currencies" => model::<appwrite_console::models::CurrencyList>(data)?,
        "databases_create"
        | "databases_get"
        | "databases_update"
        | "documents_db_create"
        | "documents_db_get"
        | "documents_db_update"
        | "tables_db_create"
        | "tables_db_get"
        | "tables_db_update"
        | "vectors_db_create"
        | "vectors_db_get"
        | "vectors_db_update" => model::<appwrite_console::models::Database>(data)?,
        "console_list_databases"
        | "databases_list"
        | "documents_db_list"
        | "tables_db_list"
        | "vectors_db_list" => model::<appwrite_console::models::DatabaseList>(data)?,
        "tables_db_create_cutover" | "tables_db_create_migration" | "tables_db_get_migration" => {
            model::<appwrite_console::models::DatabaseMigration>(data)?
        }
        "tables_db_list_migrations" => {
            model::<appwrite_console::models::DatabaseMigrationList>(data)?
        }
        "documents_db_get_status"
        | "mongo_get_status"
        | "mysql_get_status"
        | "postgresql_get_status"
        | "tables_db_get_status"
        | "vectors_db_get_status" => model::<appwrite_console::models::DatabaseStatus>(data)?,
        "documents_db_create_failover"
        | "mongo_create"
        | "mongo_create_branch"
        | "mongo_create_failover"
        | "mongo_create_migration"
        | "mongo_create_upgrade"
        | "mongo_delete_branch"
        | "mongo_get"
        | "mongo_update"
        | "mongo_update_maintenance"
        | "mysql_create"
        | "mysql_create_branch"
        | "mysql_create_failover"
        | "mysql_create_migration"
        | "mysql_create_upgrade"
        | "mysql_delete_branch"
        | "mysql_get"
        | "mysql_update"
        | "mysql_update_maintenance"
        | "postgresql_create"
        | "postgresql_create_branch"
        | "postgresql_create_extension"
        | "postgresql_create_failover"
        | "postgresql_create_migration"
        | "postgresql_create_upgrade"
        | "postgresql_delete_branch"
        | "postgresql_delete_extension"
        | "postgresql_get"
        | "postgresql_update"
        | "postgresql_update_maintenance"
        | "tables_db_create_failover"
        | "vectors_db_create_failover" => {
            model::<appwrite_console::models::DedicatedDatabase>(data)?
        }
        "mongo_create_backup"
        | "mongo_get_backup"
        | "mysql_create_backup"
        | "mysql_get_backup"
        | "postgresql_create_backup"
        | "postgresql_get_backup" => {
            model::<appwrite_console::models::DedicatedDatabaseBackup>(data)?
        }
        "mongo_list_backups" | "mysql_list_backups" | "postgresql_list_backups" => {
            model::<appwrite_console::models::DedicatedDatabaseBackupList>(data)?
        }
        "mongo_update_backup_storage"
        | "mysql_update_backup_storage"
        | "postgresql_update_backup_storage" => {
            model::<appwrite_console::models::DedicatedDatabaseBackupStorage>(data)?
        }
        "mongo_list_branches" | "mysql_list_branches" | "postgresql_list_branches" => {
            model::<appwrite_console::models::DedicatedDatabaseBranchList>(data)?
        }
        "mysql_create_execution" | "postgresql_create_execution" => {
            model::<appwrite_console::models::DedicatedDatabaseExecution>(data)?
        }
        "postgresql_list_extensions" => {
            model::<appwrite_console::models::DedicatedDatabaseExtensions>(data)?
        }
        "mongo_list" | "mysql_list" | "postgresql_list" => {
            model::<appwrite_console::models::DedicatedDatabaseList>(data)?
        }
        "mongo_update_credentials"
        | "mysql_update_credentials"
        | "postgresql_update_credentials" => {
            model::<appwrite_console::models::DedicatedDatabaseOperation>(data)?
        }
        "documents_db_list_operations"
        | "mongo_list_operations"
        | "mysql_list_operations"
        | "postgresql_list_operations"
        | "tables_db_list_operations"
        | "vectors_db_list_operations" => {
            model::<appwrite_console::models::DedicatedDatabaseOperationList>(data)?
        }
        "mongo_get_pitr" | "mysql_get_pitr" | "postgresql_get_pitr" => {
            model::<appwrite_console::models::DedicatedDatabasePITRWindows>(data)?
        }
        "mysql_get_pooler"
        | "mysql_update_pooler"
        | "postgresql_get_pooler"
        | "postgresql_update_pooler" => {
            model::<appwrite_console::models::DedicatedDatabasePooler>(data)?
        }
        "documents_db_get_replicas"
        | "mongo_get_replicas"
        | "mysql_get_replicas"
        | "postgresql_get_replicas"
        | "tables_db_get_replicas"
        | "vectors_db_get_replicas" => {
            model::<appwrite_console::models::DedicatedDatabaseReplicas>(data)?
        }
        "mongo_create_restoration"
        | "mongo_get_restoration"
        | "mongo_promote_restoration"
        | "mysql_create_restoration"
        | "mysql_get_restoration"
        | "mysql_promote_restoration"
        | "postgresql_create_restoration"
        | "postgresql_get_restoration"
        | "postgresql_promote_restoration" => {
            model::<appwrite_console::models::DedicatedDatabaseRestoration>(data)?
        }
        "mongo_list_restorations" | "mysql_list_restorations" | "postgresql_list_restorations" => {
            model::<appwrite_console::models::DedicatedDatabaseRestorationList>(data)?
        }
        "documents_db_list_specifications"
        | "mongo_list_specifications"
        | "mysql_list_specifications"
        | "postgresql_list_specifications"
        | "tables_db_list_specifications"
        | "vectors_db_list_specifications" => {
            model::<appwrite_console::models::DedicatedDatabaseSpecificationList>(data)?
        }
        "functions_create_deployment"
        | "functions_create_duplicate_deployment"
        | "functions_create_template_deployment"
        | "functions_create_vcs_deployment"
        | "functions_get_deployment"
        | "functions_update_deployment_status"
        | "sites_create_deployment"
        | "sites_create_duplicate_deployment"
        | "sites_create_template_deployment"
        | "sites_create_vcs_deployment"
        | "sites_get_deployment"
        | "sites_update_deployment_status" => model::<appwrite_console::models::Deployment>(data)?,
        "functions_list_deployments" | "sites_list_deployments" => {
            model::<appwrite_console::models::DeploymentList>(data)?
        }
        "account_create_device" | "account_get_device" => {
            model::<appwrite_console::models::Device>(data)?
        }
        "domains_create_record_a"
        | "domains_create_record_aaaa"
        | "domains_create_record_alias"
        | "domains_create_record_caa"
        | "domains_create_record_cname"
        | "domains_create_record_https"
        | "domains_create_record_mx"
        | "domains_create_record_ns"
        | "domains_create_record_srv"
        | "domains_create_record_txt"
        | "domains_get_record"
        | "domains_update_record_a"
        | "domains_update_record_aaaa"
        | "domains_update_record_alias"
        | "domains_update_record_caa"
        | "domains_update_record_cname"
        | "domains_update_record_https"
        | "domains_update_record_mx"
        | "domains_update_record_ns"
        | "domains_update_record_srv"
        | "domains_update_record_txt" => model::<appwrite_console::models::DnsRecord>(data)?,
        "domains_create_preset_google_workspace"
        | "domains_create_preset_i_cloud"
        | "domains_create_preset_mailgun"
        | "domains_create_preset_outlook"
        | "domains_create_preset_proton_mail"
        | "domains_create_preset_zoho"
        | "domains_get_preset_google_workspace"
        | "domains_get_preset_i_cloud"
        | "domains_get_preset_mailgun"
        | "domains_get_preset_outlook"
        | "domains_get_preset_proton_mail"
        | "domains_get_preset_zoho"
        | "domains_list_records" => model::<appwrite_console::models::DnsRecordsList>(data)?,
        "databases_create_document"
        | "databases_decrement_document_attribute"
        | "databases_get_document"
        | "databases_increment_document_attribute"
        | "databases_update_document"
        | "databases_upsert_document"
        | "documents_db_create_document"
        | "documents_db_decrement_document_attribute"
        | "documents_db_get_document"
        | "documents_db_increment_document_attribute"
        | "documents_db_update_document"
        | "documents_db_upsert_document"
        | "vectors_db_create_document"
        | "vectors_db_get_document"
        | "vectors_db_update_document"
        | "vectors_db_upsert_document" => model::<appwrite_console::models::Document>(data)?,
        "databases_create_documents"
        | "databases_create_query"
        | "databases_delete_documents"
        | "databases_list_documents"
        | "databases_update_documents"
        | "databases_upsert_documents"
        | "documents_db_create_documents"
        | "documents_db_create_query"
        | "documents_db_delete_documents"
        | "documents_db_list_documents"
        | "documents_db_update_documents"
        | "documents_db_upsert_documents"
        | "vectors_db_create_documents"
        | "vectors_db_create_query"
        | "vectors_db_delete_documents"
        | "vectors_db_list_documents"
        | "vectors_db_update_documents"
        | "vectors_db_upsert_documents" => model::<appwrite_console::models::DocumentList>(data)?,
        "domains_create"
        | "domains_get"
        | "domains_update_auto_renewal"
        | "domains_update_nameservers"
        | "domains_update_team"
        | "domains_update_zone"
        | "domains_verify_nameservers" => model::<appwrite_console::models::Domain>(data)?,
        "domains_get_price" => model::<appwrite_console::models::DomainPrice>(data)?,
        "domains_list_prices" => model::<appwrite_console::models::DomainPricesList>(data)?,
        "domains_create_purchase"
        | "domains_create_transfer_in"
        | "domains_update_purchase"
        | "domains_update_transfer_in" => model::<appwrite_console::models::DomainPurchase>(data)?,
        "domains_list_suggestions" => {
            model::<appwrite_console::models::DomainSuggestionsList>(data)?
        }
        "domains_create_transfer_out" => {
            model::<appwrite_console::models::DomainTransferOut>(data)?
        }
        "domains_get_transfer_status" => {
            model::<appwrite_console::models::DomainTransferStatus>(data)?
        }
        "domains_list" => model::<appwrite_console::models::DomainsList>(data)?,
        "organizations_create_downgrade_feedback" => {
            model::<appwrite_console::models::DowngradeFeedback>(data)?
        }
        "console_get_email_template"
        | "project_get_email_template"
        | "project_update_email_template" => {
            model::<appwrite_console::models::EmailTemplate>(data)?
        }
        "project_list_email_templates" => {
            model::<appwrite_console::models::EmailTemplateList>(data)?
        }
        "embeddings_create_text_embeddings" => {
            model::<appwrite_console::models::EmbeddingList>(data)?
        }
        "project_create_environment" | "project_get_environment" | "project_update_environment" => {
            model::<appwrite_console::models::Environment>(data)?
        }
        "project_list_environments" => model::<appwrite_console::models::EnvironmentList>(data)?,
        "organization_create_ephemeral_project_key" | "project_create_ephemeral_key" => {
            model::<appwrite_console::models::EphemeralKey>(data)?
        }
        "organization_create_escalation"
        | "organization_get_escalation"
        | "organization_update_escalation" => model::<appwrite_console::models::Escalation>(data)?,
        "organization_list_escalations" => model::<appwrite_console::models::EscalationList>(data)?,
        "organizations_estimation_create_organization" => {
            model::<appwrite_console::models::Estimation>(data)?
        }
        "organizations_estimation_delete_organization" => {
            model::<appwrite_console::models::EstimationDeleteOrganization>(data)?
        }
        "organizations_create_plan_estimation" => {
            model::<appwrite_console::models::EstimationPlanChange>(data)?
        }
        "organizations_estimation_update_plan" => {
            model::<appwrite_console::models::EstimationUpdatePlan>(data)?
        }
        "functions_create_execution" | "functions_get_execution" | "sites_get_log" => {
            model::<appwrite_console::models::Execution>(data)?
        }
        "functions_list_executions" | "sites_list_logs" => {
            model::<appwrite_console::models::ExecutionList>(data)?
        }
        "storage_create_file" | "storage_get_file" | "storage_update_file" => {
            model::<appwrite_console::models::File>(data)?
        }
        "storage_list_files" => model::<appwrite_console::models::FileList>(data)?,
        "sites_list_frameworks" => model::<appwrite_console::models::FrameworkList>(data)?,
        "functions_create"
        | "functions_get"
        | "functions_update"
        | "functions_update_function_deployment" => {
            model::<appwrite_console::models::Function>(data)?
        }
        "functions_list_frameworks" => {
            model::<appwrite_console::models::FunctionFrameworkList>(data)?
        }
        "functions_list" => model::<appwrite_console::models::FunctionList>(data)?,
        "growth_create_conversation" => {
            model::<appwrite_console::models::GrowthConversation>(data)?
        }
        "account_list_identities" | "users_list_identities" => {
            model::<appwrite_console::models::IdentityList>(data)?
        }
        "databases_create_index"
        | "databases_get_index"
        | "documents_db_create_index"
        | "documents_db_get_index"
        | "vectors_db_create_index"
        | "vectors_db_get_index" => model::<appwrite_console::models::Index>(data)?,
        "databases_list_indexes" | "documents_db_list_indexes" | "vectors_db_list_indexes" => {
            model::<appwrite_console::models::IndexList>(data)?
        }
        "advisor_get_insight" => model::<appwrite_console::models::Insight>(data)?,
        "advisor_list_insights" => model::<appwrite_console::models::InsightList>(data)?,
        "vcs_create_installation" | "vcs_get_installation" => {
            model::<appwrite_console::models::Installation>(data)?
        }
        "vcs_list_installations" => model::<appwrite_console::models::InstallationList>(data)?,
        "organizations_create_invoice_payment"
        | "organizations_get_invoice"
        | "organizations_validate_invoice" => model::<appwrite_console::models::Invoice>(data)?,
        "account_list_invoices" | "organizations_list_invoices" => {
            model::<appwrite_console::models::InvoiceList>(data)?
        }
        "account_create_jwt" | "users_create_jwt" => model::<appwrite_console::models::Jwt>(data)?,
        "account_create_key"
        | "account_get_key"
        | "account_update_key"
        | "organization_create_key"
        | "organization_create_project_key"
        | "organization_get_key"
        | "organization_get_project_key"
        | "organization_update_key"
        | "organization_update_project_key"
        | "project_create_key"
        | "project_get_key"
        | "project_update_key" => model::<appwrite_console::models::Key>(data)?,
        "account_list_keys"
        | "organization_list_keys"
        | "organization_list_project_keys"
        | "project_list_keys" => model::<appwrite_console::models::KeyList>(data)?,
        "locale_list_languages" => model::<appwrite_console::models::LanguageList>(data)?,
        "locale_get" => model::<appwrite_console::models::Locale>(data)?,
        "locale_list_codes" => model::<appwrite_console::models::LocaleCodeList>(data)?,
        "organization_create_membership"
        | "organization_get_membership"
        | "organization_update_membership"
        | "teams_create_membership"
        | "teams_get_membership"
        | "teams_update_membership"
        | "teams_update_membership_status" => model::<appwrite_console::models::Membership>(data)?,
        "organization_list_memberships" | "teams_list_memberships" | "users_list_memberships" => {
            model::<appwrite_console::models::MembershipList>(data)?
        }
        "messaging_create_email"
        | "messaging_create_push"
        | "messaging_create_sms"
        | "messaging_get_message"
        | "messaging_update_email"
        | "messaging_update_push"
        | "messaging_update_sms" => model::<appwrite_console::models::Message>(data)?,
        "messaging_list_messages" => model::<appwrite_console::models::MessageList>(data)?,
        "account_create_mfa_challenge" => model::<appwrite_console::models::MfaChallenge>(data)?,
        "users_get_mfa_challenge" => model::<appwrite_console::models::MfaChallengeSecret>(data)?,
        "account_list_mfa_factors" | "users_list_mfa_factors" => {
            model::<appwrite_console::models::MfaFactors>(data)?
        }
        "account_create_mfa_recovery_codes"
        | "account_get_mfa_recovery_codes"
        | "account_update_mfa_recovery_codes"
        | "users_create_mfa_recovery_codes"
        | "users_get_mfa_recovery_codes"
        | "users_update_mfa_recovery_codes" => {
            model::<appwrite_console::models::MfaRecoveryCodes>(data)?
        }
        "account_create_mfa_authenticator" => model::<appwrite_console::models::MfaType>(data)?,
        "migrations_create_appwrite_migration"
        | "migrations_create_csv_export"
        | "migrations_create_csv_import"
        | "migrations_create_firebase_migration"
        | "migrations_create_json_export"
        | "migrations_create_json_import"
        | "migrations_create_n_host_migration"
        | "migrations_create_supabase_migration"
        | "migrations_get"
        | "migrations_retry" => model::<appwrite_console::models::Migration>(data)?,
        "migrations_list" => model::<appwrite_console::models::MigrationList>(data)?,
        "migrations_get_appwrite_report"
        | "migrations_get_firebase_report"
        | "migrations_get_n_host_report"
        | "migrations_get_supabase_report" => {
            model::<appwrite_console::models::MigrationReport>(data)?
        }
        "project_create_mock_phone" | "project_get_mock_phone" | "project_update_mock_phone" => {
            model::<appwrite_console::models::MockNumber>(data)?
        }
        "project_list_mock_phones" => model::<appwrite_console::models::MockNumberList>(data)?,
        "monitors_create_dns_monitor"
        | "monitors_create_http_monitor"
        | "monitors_create_smtp_monitor"
        | "monitors_create_tcp_monitor"
        | "monitors_create_usage_monitor"
        | "monitors_get"
        | "monitors_update_dns_monitor"
        | "monitors_update_http_monitor"
        | "monitors_update_smtp_monitor"
        | "monitors_update_tcp_monitor"
        | "monitors_update_usage_monitor"
        | "organizations_get_monitor" => model::<appwrite_console::models::Monitor>(data)?,
        "monitors_list" | "organizations_list_monitors" => {
            model::<appwrite_console::models::MonitorList>(data)?
        }
        "notifications_update" => model::<appwrite_console::models::Notification>(data)?,
        "notifications_list" => model::<appwrite_console::models::NotificationList>(data)?,
        "project_update_o_auth2_amazon" => model::<appwrite_console::models::OAuth2Amazon>(data)?,
        "project_update_o_auth2_apple" => model::<appwrite_console::models::OAuth2Apple>(data)?,
        "project_update_o_auth2_appwrite" => {
            model::<appwrite_console::models::OAuth2Appwrite>(data)?
        }
        "project_update_o_auth2_atlassian" => {
            model::<appwrite_console::models::OAuth2Atlassian>(data)?
        }
        "project_update_o_auth2_auth0" => model::<appwrite_console::models::OAuth2Auth0>(data)?,
        "project_update_o_auth2_authentik" => {
            model::<appwrite_console::models::OAuth2Authentik>(data)?
        }
        "project_update_o_auth2_autodesk" => {
            model::<appwrite_console::models::OAuth2Autodesk>(data)?
        }
        "project_update_o_auth2_bird" => model::<appwrite_console::models::OAuth2Bird>(data)?,
        "project_update_o_auth2_bitbucket" => {
            model::<appwrite_console::models::OAuth2Bitbucket>(data)?
        }
        "project_update_o_auth2_bitly" => model::<appwrite_console::models::OAuth2Bitly>(data)?,
        "project_update_o_auth2_box" => model::<appwrite_console::models::OAuth2Box>(data)?,
        "project_update_o_auth2_clerk" => model::<appwrite_console::models::OAuth2Clerk>(data)?,
        "project_update_o_auth2_cloudflare" => {
            model::<appwrite_console::models::OAuth2Cloudflare>(data)?
        }
        "project_update_o_auth2_dailymotion" => {
            model::<appwrite_console::models::OAuth2Dailymotion>(data)?
        }
        "project_update_o_auth2_discord" => model::<appwrite_console::models::OAuth2Discord>(data)?,
        "project_update_o_auth2_disqus" => model::<appwrite_console::models::OAuth2Disqus>(data)?,
        "project_update_o_auth2_dropbox" => model::<appwrite_console::models::OAuth2Dropbox>(data)?,
        "project_update_o_auth2_etsy" => model::<appwrite_console::models::OAuth2Etsy>(data)?,
        "project_update_o_auth2_facebook" => {
            model::<appwrite_console::models::OAuth2Facebook>(data)?
        }
        "project_update_o_auth2_figma" => model::<appwrite_console::models::OAuth2Figma>(data)?,
        "project_update_o_auth2_fusion_auth" => {
            model::<appwrite_console::models::OAuth2FusionAuth>(data)?
        }
        "project_update_o_auth2_git_hub" => model::<appwrite_console::models::OAuth2Github>(data)?,
        "project_update_o_auth2_gitlab" => model::<appwrite_console::models::OAuth2Gitlab>(data)?,
        "project_update_o_auth2_google" => model::<appwrite_console::models::OAuth2Google>(data)?,
        "project_update_o_auth2_hugging_face" => {
            model::<appwrite_console::models::OAuth2HuggingFace>(data)?
        }
        "project_update_o_auth2_instagram" => {
            model::<appwrite_console::models::OAuth2Instagram>(data)?
        }
        "project_update_o_auth2_kakao" => model::<appwrite_console::models::OAuth2Kakao>(data)?,
        "project_update_o_auth2_keycloak" => {
            model::<appwrite_console::models::OAuth2Keycloak>(data)?
        }
        "project_update_o_auth2_kick" => model::<appwrite_console::models::OAuth2Kick>(data)?,
        "project_update_o_auth2_line" => model::<appwrite_console::models::OAuth2Line>(data)?,
        "project_update_o_auth2_linear" => model::<appwrite_console::models::OAuth2Linear>(data)?,
        "project_update_o_auth2_linkedin" => {
            model::<appwrite_console::models::OAuth2Linkedin>(data)?
        }
        "project_update_o_auth2_microsoft" => {
            model::<appwrite_console::models::OAuth2Microsoft>(data)?
        }
        "project_update_o_auth2_naver" => model::<appwrite_console::models::OAuth2Naver>(data)?,
        "project_update_o_auth2_netlify" => model::<appwrite_console::models::OAuth2Netlify>(data)?,
        "project_update_o_auth2_notion" => model::<appwrite_console::models::OAuth2Notion>(data)?,
        "project_update_o_auth2_oidc" => model::<appwrite_console::models::OAuth2Oidc>(data)?,
        "project_update_o_auth2_okta" => model::<appwrite_console::models::OAuth2Okta>(data)?,
        "project_update_o_auth2_patreon" => model::<appwrite_console::models::OAuth2Patreon>(data)?,
        "project_update_o_auth2_paypal" | "project_update_o_auth2_paypal_sandbox" => {
            model::<appwrite_console::models::OAuth2Paypal>(data)?
        }
        "project_update_o_auth2_podio" => model::<appwrite_console::models::OAuth2Podio>(data)?,
        "project_list_o_auth2_providers" => {
            model::<appwrite_console::models::OAuth2ProviderList>(data)?
        }
        "project_update_o_auth2_railway" => model::<appwrite_console::models::OAuth2Railway>(data)?,
        "project_update_o_auth2_reddit" => model::<appwrite_console::models::OAuth2Reddit>(data)?,
        "project_update_o_auth2_resend" => model::<appwrite_console::models::OAuth2Resend>(data)?,
        "project_update_o_auth2_roblox" => model::<appwrite_console::models::OAuth2Roblox>(data)?,
        "project_update_o_auth2_salesforce" => {
            model::<appwrite_console::models::OAuth2Salesforce>(data)?
        }
        "project_update_o_auth2_slack" => model::<appwrite_console::models::OAuth2Slack>(data)?,
        "project_update_o_auth2_spotify" => model::<appwrite_console::models::OAuth2Spotify>(data)?,
        "project_update_o_auth2_strava" => model::<appwrite_console::models::OAuth2Strava>(data)?,
        "project_update_o_auth2_stripe" => model::<appwrite_console::models::OAuth2Stripe>(data)?,
        "project_update_o_auth2_supabase" => {
            model::<appwrite_console::models::OAuth2Supabase>(data)?
        }
        "project_update_o_auth2_tik_tok" => model::<appwrite_console::models::OAuth2TikTok>(data)?,
        "project_update_o_auth2_tradeshift" | "project_update_o_auth2_tradeshift_sandbox" => {
            model::<appwrite_console::models::OAuth2Tradeshift>(data)?
        }
        "project_update_o_auth2_twitch" => model::<appwrite_console::models::OAuth2Twitch>(data)?,
        "project_update_o_auth2_vk" => model::<appwrite_console::models::OAuth2VK>(data)?,
        "project_update_o_auth2_vercel" => model::<appwrite_console::models::OAuth2Vercel>(data)?,
        "project_update_o_auth2_vipps" | "project_update_o_auth2_vipps_sandbox" => {
            model::<appwrite_console::models::OAuth2Vipps>(data)?
        }
        "project_update_o_auth2_webflow" => model::<appwrite_console::models::OAuth2Webflow>(data)?,
        "project_update_o_auth2_word_press" => {
            model::<appwrite_console::models::OAuth2WordPress>(data)?
        }
        "project_update_o_auth2_work_os" => model::<appwrite_console::models::OAuth2WorkOS>(data)?,
        "project_update_o_auth2_x" => model::<appwrite_console::models::OAuth2X>(data)?,
        "project_update_o_auth2_yahoo" => model::<appwrite_console::models::OAuth2Yahoo>(data)?,
        "project_update_o_auth2_yandex" => model::<appwrite_console::models::OAuth2Yandex>(data)?,
        "project_update_o_auth2_zoho" => model::<appwrite_console::models::OAuth2Zoho>(data)?,
        "project_update_o_auth2_zoom" => model::<appwrite_console::models::OAuth2Zoom>(data)?,
        "oauth2_approve" => model::<appwrite_console::models::Oauth2Approve>(data)?,
        "oauth2_authorize" | "oauth2_authorize_post" => {
            model::<appwrite_console::models::Oauth2Authorize>(data)?
        }
        "account_get_consent" => model::<appwrite_console::models::Oauth2Consent>(data)?,
        "account_list_consents" => model::<appwrite_console::models::Oauth2ConsentList>(data)?,
        "account_get_consent_token" => model::<appwrite_console::models::Oauth2ConsentToken>(data)?,
        "account_list_consent_tokens" => {
            model::<appwrite_console::models::Oauth2ConsentTokenList>(data)?
        }
        "oauth2_create_device_authorization" => {
            model::<appwrite_console::models::Oauth2DeviceAuthorization>(data)?
        }
        "oauth2_create_grant" | "oauth2_get_grant" => {
            model::<appwrite_console::models::Oauth2Grant>(data)?
        }
        "oauth2_list_organizations" => {
            model::<appwrite_console::models::Oauth2OrganizationList>(data)?
        }
        "oauth2_create_par" => model::<appwrite_console::models::Oauth2PAR>(data)?,
        "oauth2_list_projects" => model::<appwrite_console::models::Oauth2ProjectList>(data)?,
        "oauth2_reject" => model::<appwrite_console::models::Oauth2Reject>(data)?,
        "apps_create_installation_token" | "oauth2_create_token" => {
            model::<appwrite_console::models::Oauth2Token>(data)?
        }
        "console_create_program_membership"
        | "organization_get"
        | "organization_update"
        | "organizations_delete_backup_payment_method"
        | "organizations_delete_default_payment_method"
        | "organizations_set_backup_payment_method"
        | "organizations_set_billing_address"
        | "organizations_set_billing_email"
        | "organizations_set_billing_tax_id"
        | "organizations_set_default_payment_method"
        | "organizations_update_budget"
        | "organizations_update_plan"
        | "organizations_update_review_credits"
        | "organizations_validate_payment" => {
            model::<appwrite_console::models::Organization>(data)?
        }
        "organizations_list" => model::<appwrite_console::models::OrganizationList>(data)?,
        "account_get_passkey"
        | "account_update_passkey"
        | "account_update_passkey_verification"
        | "users_get_passkey"
        | "users_update_passkey" => model::<appwrite_console::models::Passkey>(data)?,
        "account_create_passkey" | "account_create_passkey_token" => {
            model::<appwrite_console::models::PasskeyChallenge>(data)?
        }
        "account_list_passkeys" | "users_list_passkeys" => {
            model::<appwrite_console::models::PasskeyList>(data)?
        }
        "account_create_payment_method"
        | "account_get_payment_method"
        | "account_update_payment_method"
        | "account_update_payment_method_mandate_options"
        | "account_update_payment_method_provider"
        | "organizations_get_payment_method" => {
            model::<appwrite_console::models::PaymentMethod>(data)?
        }
        "account_list_payment_methods" => {
            model::<appwrite_console::models::PaymentMethodList>(data)?
        }
        "locale_list_countries_phones" => model::<appwrite_console::models::PhoneList>(data)?,
        "project_create_android_platform" | "project_update_android_platform" => {
            model::<appwrite_console::models::PlatformAndroid>(data)?
        }
        "project_create_apple_platform" | "project_update_apple_platform" => {
            model::<appwrite_console::models::PlatformApple>(data)?
        }
        "project_create_linux_platform" | "project_update_linux_platform" => {
            model::<appwrite_console::models::PlatformLinux>(data)?
        }
        "project_list_platforms" => model::<appwrite_console::models::PlatformList>(data)?,
        "project_create_web_platform" | "project_update_web_platform" => {
            model::<appwrite_console::models::PlatformWeb>(data)?
        }
        "project_create_windows_platform" | "project_update_windows_platform" => {
            model::<appwrite_console::models::PlatformWindows>(data)?
        }
        "project_list_policies" => model::<appwrite_console::models::PolicyList>(data)?,
        "project_update_password_strength_policy" => {
            model::<appwrite_console::models::PolicyPasswordStrength>(data)?
        }
        "console_list_postgres_extensions" => {
            model::<appwrite_console::models::PostgresExtensionList>(data)?
        }
        "account_get_prefs"
        | "project_get_prefs"
        | "project_update_prefs"
        | "teams_get_prefs"
        | "teams_update_prefs"
        | "users_get_prefs"
        | "users_update_prefs" => model::<appwrite_console::models::Preferences>(data)?,
        "presences_get" | "presences_update" | "presences_upsert" => {
            model::<appwrite_console::models::Presence>(data)?
        }
        "presences_list" => model::<appwrite_console::models::PresenceList>(data)?,
        "console_get_program" => model::<appwrite_console::models::Program>(data)?,
        "organization_create_project"
        | "organization_get_project"
        | "organization_update_project"
        | "organization_update_project_transfer_status"
        | "project_get"
        | "project_update_account_devices_policy"
        | "project_update_auth_method"
        | "project_update_deny_aliased_email_policy"
        | "project_update_deny_corporate_email_policy"
        | "project_update_deny_disposable_email_policy"
        | "project_update_deny_free_email_policy"
        | "project_update_deny_realtime_guests_policy"
        | "project_update_labels"
        | "project_update_ldap"
        | "project_update_membership_privacy_policy"
        | "project_update_mfa_factors_policy"
        | "project_update_o_auth2_server"
        | "project_update_passkey_policy"
        | "project_update_password_dictionary_policy"
        | "project_update_password_history_policy"
        | "project_update_password_personal_data_policy"
        | "project_update_password_pwned_policy"
        | "project_update_password_rotation_policy"
        | "project_update_protocol"
        | "project_update_service"
        | "project_update_session_alert_policy"
        | "project_update_session_duration_policy"
        | "project_update_session_invalidation_policy"
        | "project_update_session_limit_policy"
        | "project_update_smtp"
        | "project_update_user_limit_policy"
        | "projects_update_team" => model::<appwrite_console::models::Project>(data)?,
        "organization_list_projects" => model::<appwrite_console::models::ProjectList>(data)?,
        "messaging_create_apns_provider"
        | "messaging_create_appwrite_provider"
        | "messaging_create_bird_email_provider"
        | "messaging_create_bird_sms_provider"
        | "messaging_create_fcm_provider"
        | "messaging_create_mailgun_provider"
        | "messaging_create_msg91_provider"
        | "messaging_create_resend_provider"
        | "messaging_create_sendgrid_provider"
        | "messaging_create_ses_provider"
        | "messaging_create_smtp_provider"
        | "messaging_create_telesign_provider"
        | "messaging_create_textmagic_provider"
        | "messaging_create_twilio_provider"
        | "messaging_create_vonage_provider"
        | "messaging_get_provider"
        | "messaging_update_apns_provider"
        | "messaging_update_appwrite_provider"
        | "messaging_update_bird_email_provider"
        | "messaging_update_bird_sms_provider"
        | "messaging_update_fcm_provider"
        | "messaging_update_mailgun_provider"
        | "messaging_update_msg91_provider"
        | "messaging_update_resend_provider"
        | "messaging_update_sendgrid_provider"
        | "messaging_update_ses_provider"
        | "messaging_update_smtp_provider"
        | "messaging_update_telesign_provider"
        | "messaging_update_textmagic_provider"
        | "messaging_update_twilio_provider"
        | "messaging_update_vonage_provider" => model::<appwrite_console::models::Provider>(data)?,
        "messaging_list_providers" => model::<appwrite_console::models::ProviderList>(data)?,
        "vcs_create_repository" | "vcs_get_repository" => {
            model::<appwrite_console::models::ProviderRepository>(data)?
        }
        "proxy_create_invalidation" => model::<appwrite_console::models::ProxyInvalidation>(data)?,
        "proxy_create_api_rule"
        | "proxy_create_function_rule"
        | "proxy_create_redirect_rule"
        | "proxy_create_site_rule"
        | "proxy_create_smtp_rule"
        | "proxy_get_rule"
        | "proxy_update_function_rule"
        | "proxy_update_redirect_rule"
        | "proxy_update_rule_status"
        | "proxy_update_site_rule" => model::<appwrite_console::models::ProxyRule>(data)?,
        "proxy_list_rules" => model::<appwrite_console::models::ProxyRuleList>(data)?,
        "account_create_qr_token" | "account_get_qr_token" | "account_update_qr_token_status" => {
            model::<appwrite_console::models::QrToken>(data)?
        }
        "account_get_qr_token_status" => model::<appwrite_console::models::QrTokenApproval>(data)?,
        "advisor_get_report" => model::<appwrite_console::models::Report>(data)?,
        "advisor_list_reports" => model::<appwrite_console::models::ReportList>(data)?,
        "tokens_create_file_token" | "tokens_get" | "tokens_update" => {
            model::<appwrite_console::models::ResourceToken>(data)?
        }
        "tokens_list" => model::<appwrite_console::models::ResourceTokenList>(data)?,
        "organizations_get_scopes" => model::<appwrite_console::models::Roles>(data)?,
        "tables_db_create_row"
        | "tables_db_decrement_row_column"
        | "tables_db_get_row"
        | "tables_db_increment_row_column"
        | "tables_db_update_row"
        | "tables_db_upsert_row" => model::<appwrite_console::models::Row>(data)?,
        "tables_db_create_query"
        | "tables_db_create_rows"
        | "tables_db_delete_rows"
        | "tables_db_list_rows"
        | "tables_db_update_rows"
        | "tables_db_upsert_rows" => model::<appwrite_console::models::RowList>(data)?,
        "functions_list_runtimes" => model::<appwrite_console::models::RuntimeList>(data)?,
        "logs_get" => model::<appwrite_console::models::RuntimeLog>(data)?,
        "logs_list" => model::<appwrite_console::models::RuntimeLogList>(data)?,
        "sandboxes_create" | "sandboxes_get" | "sandboxes_update_status" => {
            model::<appwrite_console::models::Sandbox>(data)?
        }
        "sandboxes_create_execution" => model::<appwrite_console::models::SandboxExecution>(data)?,
        "sandboxes_create_file" => model::<appwrite_console::models::SandboxFile>(data)?,
        "sandboxes_list_files" => model::<appwrite_console::models::SandboxFileList>(data)?,
        "sandboxes_list" => model::<appwrite_console::models::SandboxList>(data)?,
        "sandboxes_list_ports" => model::<appwrite_console::models::SandboxPortList>(data)?,
        "sandboxes_create_process" | "sandboxes_get_process" | "sandboxes_update_process_size" => {
            model::<appwrite_console::models::SandboxProcess>(data)?
        }
        "sandboxes_list_processes" => model::<appwrite_console::models::SandboxProcessList>(data)?,
        "sandboxes_get_process_output" => {
            model::<appwrite_console::models::SandboxProcessOutput>(data)?
        }
        "projects_create_schedule" | "projects_get_schedule" => {
            model::<appwrite_console::models::Schedule>(data)?
        }
        "projects_list_schedules" => model::<appwrite_console::models::ScheduleList>(data)?,
        "account_create_anonymous_session"
        | "account_create_email_password_session"
        | "account_create_id_token_session"
        | "account_create_ldap_session"
        | "account_create_session"
        | "account_get_session"
        | "account_update_device_session"
        | "account_update_magic_url_session"
        | "account_update_mfa_challenge"
        | "account_update_phone_session"
        | "account_update_session"
        | "users_create_session" => model::<appwrite_console::models::Session>(data)?,
        "account_list_sessions" | "users_list_sessions" => {
            model::<appwrite_console::models::SessionList>(data)?
        }
        "sites_create"
        | "sites_get"
        | "sites_update"
        | "sites_update_analytics"
        | "sites_update_site_deployment" => model::<appwrite_console::models::Site>(data)?,
        "sites_list" => model::<appwrite_console::models::SiteList>(data)?,
        "functions_list_specifications" | "sites_list_specifications" => {
            model::<appwrite_console::models::SpecificationList>(data)?
        }
        "teams_create_sso_domain" | "teams_get_sso_domain" | "teams_update_sso_domain_status" => {
            model::<appwrite_console::models::SsoDomain>(data)?
        }
        "teams_list_sso_domains" => model::<appwrite_console::models::SsoDomainList>(data)?,
        "teams_create_oidc_sso_provider"
        | "teams_get_sso_provider"
        | "teams_update_oidc_sso_provider" => model::<appwrite_console::models::SsoProvider>(data)?,
        "teams_list_sso_providers" => model::<appwrite_console::models::SsoProviderList>(data)?,
        "account_list_sso_providers" => {
            model::<appwrite_console::models::SsoSignInProviderList>(data)?
        }
        "projects_update_stage" => model::<appwrite_console::models::Stage>(data)?,
        "projects_list_stages" => model::<appwrite_console::models::StageList>(data)?,
        "messaging_create_subscriber" | "messaging_get_subscriber" => {
            model::<appwrite_console::models::Subscriber>(data)?
        }
        "messaging_list_subscribers" => model::<appwrite_console::models::SubscriberList>(data)?,
        "tables_db_create_table" | "tables_db_get_table" | "tables_db_update_table" => {
            model::<appwrite_console::models::Table>(data)?
        }
        "tables_db_list_tables" => model::<appwrite_console::models::TableList>(data)?,
        "account_create_push_target"
        | "account_update_push_target"
        | "users_create_target"
        | "users_get_target"
        | "users_update_target" => model::<appwrite_console::models::Target>(data)?,
        "messaging_list_targets" | "users_list_targets" => {
            model::<appwrite_console::models::TargetList>(data)?
        }
        "avatars_update_team_photo"
        | "teams_create"
        | "teams_get"
        | "teams_update_name"
        | "teams_update_sso_required" => model::<appwrite_console::models::Team>(data)?,
        "teams_list" => model::<appwrite_console::models::TeamList>(data)?,
        "functions_get_template" => model::<appwrite_console::models::TemplateFunction>(data)?,
        "functions_list_templates" => {
            model::<appwrite_console::models::TemplateFunctionList>(data)?
        }
        "sites_get_template" => model::<appwrite_console::models::TemplateSite>(data)?,
        "sites_list_templates" => model::<appwrite_console::models::TemplateSiteList>(data)?,
        "account_create_email_token"
        | "account_create_email_verification"
        | "account_create_email_verification_otp"
        | "account_create_magic_url_token"
        | "account_create_phone_token"
        | "account_create_phone_verification"
        | "account_create_recovery"
        | "account_create_recovery_otp"
        | "account_create_verification"
        | "account_update_email_verification"
        | "account_update_email_verification_otp"
        | "account_update_phone_verification"
        | "account_update_recovery"
        | "account_update_recovery_otp"
        | "account_update_verification"
        | "users_create_token" => model::<appwrite_console::models::Token>(data)?,
        "account_update_passkey_token" => model::<appwrite_console::models::TokenSecret>(data)?,
        "messaging_create_topic" | "messaging_get_topic" | "messaging_update_topic" => {
            model::<appwrite_console::models::Topic>(data)?
        }
        "messaging_list_topics" => model::<appwrite_console::models::TopicList>(data)?,
        "databases_create_operations"
        | "databases_create_transaction"
        | "databases_get_transaction"
        | "databases_update_transaction"
        | "documents_db_create_transaction"
        | "documents_db_get_transaction"
        | "documents_db_update_transaction"
        | "tables_db_create_operations"
        | "tables_db_create_transaction"
        | "tables_db_get_transaction"
        | "tables_db_update_transaction"
        | "vectors_db_create_operations"
        | "vectors_db_create_transaction"
        | "vectors_db_get_transaction"
        | "vectors_db_update_transaction" => model::<appwrite_console::models::Transaction>(data)?,
        "databases_list_transactions"
        | "documents_db_list_transactions"
        | "tables_db_list_transactions"
        | "vectors_db_list_transactions" => {
            model::<appwrite_console::models::TransactionList>(data)?
        }
        "organization_create_project_transfer" | "organization_get_project_transfer" => {
            model::<appwrite_console::models::Transfer>(data)?
        }
        "organization_list_project_transfers" => {
            model::<appwrite_console::models::TransferList>(data)?
        }
        "apps_get_usage" => model::<appwrite_console::models::UsageApp>(data)?,
        "usage_list_events" => model::<appwrite_console::models::UsageEventList>(data)?,
        "usage_list_gauges" => model::<appwrite_console::models::UsageGaugeList>(data)?,
        "organizations_get_usage" => model::<appwrite_console::models::UsageOrganization>(data)?,
        "presences_get_usage" => model::<appwrite_console::models::UsagePresence>(data)?,
        "users_get_usage" => model::<appwrite_console::models::UsageUsers>(data)?,
        "account_create"
        | "account_get"
        | "account_update_email"
        | "account_update_mfa"
        | "account_update_mfa_authenticator"
        | "account_update_name"
        | "account_update_password"
        | "account_update_phone"
        | "account_update_prefs"
        | "account_update_status"
        | "users_create"
        | "users_create_argon2_user"
        | "users_create_bcrypt_user"
        | "users_create_md5_user"
        | "users_create_ph_pass_user"
        | "users_create_scrypt_modified_user"
        | "users_create_scrypt_user"
        | "users_create_sha_user"
        | "users_get"
        | "users_update_email"
        | "users_update_email_verification"
        | "users_update_impersonator"
        | "users_update_labels"
        | "users_update_mfa"
        | "users_update_name"
        | "users_update_password"
        | "users_update_phone"
        | "users_update_phone_verification"
        | "users_update_status" => model::<appwrite_console::models::User>(data)?,
        "users_list" => model::<appwrite_console::models::UserList>(data)?,
        "functions_create_variable"
        | "functions_get_variable"
        | "functions_update_variable"
        | "project_create_variable"
        | "project_get_variable"
        | "project_update_variable"
        | "sites_create_variable"
        | "sites_get_variable"
        | "sites_update_variable" => model::<appwrite_console::models::Variable>(data)?,
        "functions_list_variables" | "project_list_variables" | "sites_list_variables" => {
            model::<appwrite_console::models::VariableList>(data)?
        }
        "vcs_get_repository_contents" => model::<appwrite_console::models::VcsContentList>(data)?,
        "vcs_list_namespaces" => model::<appwrite_console::models::VcsNamespaceList>(data)?,
        "vectors_db_create_collection"
        | "vectors_db_get_collection"
        | "vectors_db_update_collection" => {
            model::<appwrite_console::models::VectorsdbCollection>(data)?
        }
        "vectors_db_list_collections" => {
            model::<appwrite_console::models::VectorsdbCollectionList>(data)?
        }
        "videos_create" | "videos_get" | "videos_update" => {
            model::<appwrite_console::models::Video>(data)?
        }
        "videos_create_caption" | "videos_update_caption" => {
            model::<appwrite_console::models::VideoCaption>(data)?
        }
        "videos_list_captions" => model::<appwrite_console::models::VideoCaptionList>(data)?,
        "videos_list_codecs" => model::<appwrite_console::models::VideoCodecList>(data)?,
        "videos_list" => model::<appwrite_console::models::VideoList>(data)?,
        "project_create_video_profile"
        | "project_get_video_profile"
        | "project_update_video_profile" => model::<appwrite_console::models::VideoProfile>(data)?,
        "project_list_video_profiles" => model::<appwrite_console::models::VideoProfileList>(data)?,
        "videos_create_rendition" | "videos_get_rendition" => {
            model::<appwrite_console::models::VideoRendition>(data)?
        }
        "videos_list_renditions" => model::<appwrite_console::models::VideoRenditionList>(data)?,
        "waf_create_bypass_rule" | "waf_update_bypass_rule" => {
            model::<appwrite_console::models::WafRuleBypass>(data)?
        }
        "waf_create_challenge_rule" | "waf_update_challenge_rule" => {
            model::<appwrite_console::models::WafRuleChallenge>(data)?
        }
        "waf_create_deny_rule" | "waf_update_deny_rule" => {
            model::<appwrite_console::models::WafRuleDeny>(data)?
        }
        "waf_list_rules" => model::<appwrite_console::models::WafRuleList>(data)?,
        "waf_create_rate_limit_rule" | "waf_update_rate_limit_rule" => {
            model::<appwrite_console::models::WafRuleRateLimit>(data)?
        }
        "waf_create_redirect_rule" | "waf_update_redirect_rule" => {
            model::<appwrite_console::models::WafRuleRedirect>(data)?
        }
        "webhooks_create" | "webhooks_get" | "webhooks_update" | "webhooks_update_secret" => {
            model::<appwrite_console::models::Webhook>(data)?
        }
        "webhooks_list" => model::<appwrite_console::models::WebhookList>(data)?,
        _ => return Ok(data.clone()),
    };
    match tool {
        "avatars_update_photo" => numbers("Account", &mut value),
        "activities_list_events" => numbers("ActivityEventList", &mut value),
        "organizations_confirm_addon_payment"
        | "organizations_create_baa_addon"
        | "organizations_create_premium_geo_db_addon"
        | "organizations_create_sso_addon"
        | "organizations_get_addon"
        | "projects_confirm_addon_payment"
        | "projects_create_ldap_addon"
        | "projects_create_premium_geo_db_addon"
        | "projects_create_sso_addon"
        | "projects_get_addon" => numbers("Addon", &mut value),
        "organizations_list_addons" | "projects_list_addons" => numbers("AddonList", &mut value),
        "organizations_get_addon_price" | "projects_get_addon_price" => {
            numbers("AddonPrice", &mut value)
        }
        "affiliates_list_links" => numbers("AffiliateLinkList", &mut value),
        "affiliates_list_referrals" => numbers("AffiliateReferralList", &mut value),
        "affiliates_list_rewards" => numbers("AffiliateRewardList", &mut value),
        "organizations_get_aggregation" => numbers("AggregationTeam", &mut value),
        "organizations_list_aggregations" => numbers("AggregationTeamList", &mut value),
        "alerts_get"
        | "alerts_update"
        | "organizations_get_alert"
        | "organizations_update_alert" => numbers("Alert", &mut value),
        "alerts_list" | "organizations_list_alerts" => numbers("AlertList", &mut value),
        "analytics_list_annotations" => numbers("AnalyticsAnnotationList", &mut value),
        "analytics_list_goals" => numbers("AnalyticsGoalList", &mut value),
        "analytics_list_metrics" => numbers("AnalyticsMetricList", &mut value),
        "analytics_list_properties" => numbers("AnalyticsPropertyList", &mut value),
        "apps_create" | "apps_get" | "apps_update" | "apps_update_labels" | "apps_update_team" => {
            numbers("App", &mut value)
        }
        "apps_list_installations"
        | "organization_list_installations"
        | "teams_list_installations" => numbers("AppInstallationList", &mut value),
        "apps_list_keys" => numbers("AppKeyList", &mut value),
        "apps_list_installation_scopes" | "apps_list_o_auth2_scopes" => {
            numbers("AppScopeList", &mut value)
        }
        "apps_list_secrets" => numbers("AppSecretList", &mut value),
        "apps_list" => numbers("AppsList", &mut value),
        "databases_list_attributes" => numbers("AttributeList", &mut value),
        "databases_create_string_attribute" | "databases_update_string_attribute" => {
            numbers("AttributeString", &mut value)
        }
        "databases_create_varchar_attribute" | "databases_update_varchar_attribute" => {
            numbers("AttributeVarchar", &mut value)
        }
        "backups_list_archives" => numbers("BackupArchiveList", &mut value),
        "backups_create_policy"
        | "backups_get_policy"
        | "backups_update_policy"
        | "mongo_create_backup_policy"
        | "mongo_get_backup_policy"
        | "mongo_update_backup_policy"
        | "mysql_create_backup_policy"
        | "mysql_get_backup_policy"
        | "mysql_update_backup_policy"
        | "postgresql_create_backup_policy"
        | "postgresql_get_backup_policy"
        | "postgresql_update_backup_policy" => numbers("BackupPolicy", &mut value),
        "backups_list_policies"
        | "mongo_list_backup_policies"
        | "mysql_list_backup_policies"
        | "postgresql_list_backup_policies" => numbers("BackupPolicyList", &mut value),
        "backups_list_restorations" => numbers("BackupRestorationList", &mut value),
        "account_list_billing_addresses" => numbers("BillingAddressList", &mut value),
        "console_get_plan" | "organizations_get_plan" => numbers("BillingPlan", &mut value),
        "console_get_plans" => numbers("BillingPlanList", &mut value),
        "vcs_list_repository_branches" => numbers("BranchList", &mut value),
        "storage_create_bucket" | "storage_get_bucket" | "storage_update_bucket" => {
            numbers("Bucket", &mut value)
        }
        "storage_list_buckets" => numbers("BucketList", &mut value),
        "console_get_campaign" => numbers("Campaign", &mut value),
        "databases_create_collection"
        | "databases_get_collection"
        | "databases_update_collection"
        | "documents_db_create_collection"
        | "documents_db_get_collection"
        | "documents_db_update_collection" => numbers("Collection", &mut value),
        "databases_list_collections" | "documents_db_list_collections" => {
            numbers("CollectionList", &mut value)
        }
        "console_suggest_indexes" | "tables_db_list_indexes" => {
            numbers("ColumnIndexList", &mut value)
        }
        "console_suggest_columns" | "tables_db_list_columns" => numbers("ColumnList", &mut value),
        "tables_db_create_string_column" | "tables_db_update_string_column" => {
            numbers("ColumnString", &mut value)
        }
        "tables_db_create_varchar_column" | "tables_db_update_varchar_column" => {
            numbers("ColumnVarchar", &mut value)
        }
        "console_list_organization_scopes" | "console_list_project_scopes" => {
            numbers("ConsoleKeyScopeList", &mut value)
        }
        "console_list_o_auth2_providers" => numbers("ConsoleOAuth2ProviderList", &mut value),
        "console_list_regions" | "organizations_list_regions" => {
            numbers("ConsoleRegionList", &mut value)
        }
        "console_variables" => numbers("ConsoleVariables", &mut value),
        "locale_list_continents" => numbers("ContinentList", &mut value),
        "locale_list_countries" | "locale_list_countries_eu" => numbers("CountryList", &mut value),
        "account_get_coupon" | "console_get_coupon" => numbers("Coupon", &mut value),
        "organizations_get_available_credits" => numbers("CreditAvailable", &mut value),
        "organizations_list_credits" => numbers("CreditList", &mut value),
        "locale_list_currencies" => numbers("CurrencyList", &mut value),
        "databases_create"
        | "databases_get"
        | "databases_update"
        | "documents_db_create"
        | "documents_db_get"
        | "documents_db_update"
        | "tables_db_create"
        | "tables_db_get"
        | "tables_db_update"
        | "vectors_db_create"
        | "vectors_db_get"
        | "vectors_db_update" => numbers("Database", &mut value),
        "console_list_databases"
        | "databases_list"
        | "documents_db_list"
        | "tables_db_list"
        | "vectors_db_list" => numbers("DatabaseList", &mut value),
        "tables_db_create_cutover" | "tables_db_create_migration" | "tables_db_get_migration" => {
            numbers("DatabaseMigration", &mut value)
        }
        "tables_db_list_migrations" => numbers("DatabaseMigrationList", &mut value),
        "documents_db_get_status"
        | "mongo_get_status"
        | "mysql_get_status"
        | "postgresql_get_status"
        | "tables_db_get_status"
        | "vectors_db_get_status" => numbers("DatabaseStatus", &mut value),
        "documents_db_create_failover"
        | "mongo_create"
        | "mongo_create_branch"
        | "mongo_create_failover"
        | "mongo_create_migration"
        | "mongo_create_upgrade"
        | "mongo_delete_branch"
        | "mongo_get"
        | "mongo_update"
        | "mongo_update_maintenance"
        | "mysql_create"
        | "mysql_create_branch"
        | "mysql_create_failover"
        | "mysql_create_migration"
        | "mysql_create_upgrade"
        | "mysql_delete_branch"
        | "mysql_get"
        | "mysql_update"
        | "mysql_update_maintenance"
        | "postgresql_create"
        | "postgresql_create_branch"
        | "postgresql_create_extension"
        | "postgresql_create_failover"
        | "postgresql_create_migration"
        | "postgresql_create_upgrade"
        | "postgresql_delete_branch"
        | "postgresql_delete_extension"
        | "postgresql_get"
        | "postgresql_update"
        | "postgresql_update_maintenance"
        | "tables_db_create_failover"
        | "vectors_db_create_failover" => numbers("DedicatedDatabase", &mut value),
        "mongo_create_backup"
        | "mongo_get_backup"
        | "mysql_create_backup"
        | "mysql_get_backup"
        | "postgresql_create_backup"
        | "postgresql_get_backup" => numbers("DedicatedDatabaseBackup", &mut value),
        "mongo_list_backups" | "mysql_list_backups" | "postgresql_list_backups" => {
            numbers("DedicatedDatabaseBackupList", &mut value)
        }
        "mongo_list_branches" | "mysql_list_branches" | "postgresql_list_branches" => {
            numbers("DedicatedDatabaseBranchList", &mut value)
        }
        "mysql_create_execution" | "postgresql_create_execution" => {
            numbers("DedicatedDatabaseExecution", &mut value)
        }
        "postgresql_list_extensions" => numbers("DedicatedDatabaseExtensions", &mut value),
        "mongo_list" | "mysql_list" | "postgresql_list" => {
            numbers("DedicatedDatabaseList", &mut value)
        }
        "mongo_update_credentials"
        | "mysql_update_credentials"
        | "postgresql_update_credentials" => numbers("DedicatedDatabaseOperation", &mut value),
        "documents_db_list_operations"
        | "mongo_list_operations"
        | "mysql_list_operations"
        | "postgresql_list_operations"
        | "tables_db_list_operations"
        | "vectors_db_list_operations" => numbers("DedicatedDatabaseOperationList", &mut value),
        "mysql_get_pooler"
        | "mysql_update_pooler"
        | "postgresql_get_pooler"
        | "postgresql_update_pooler" => numbers("DedicatedDatabasePooler", &mut value),
        "documents_db_get_replicas"
        | "mongo_get_replicas"
        | "mysql_get_replicas"
        | "postgresql_get_replicas"
        | "tables_db_get_replicas"
        | "vectors_db_get_replicas" => numbers("DedicatedDatabaseReplicas", &mut value),
        "mongo_list_restorations" | "mysql_list_restorations" | "postgresql_list_restorations" => {
            numbers("DedicatedDatabaseRestorationList", &mut value)
        }
        "documents_db_list_specifications"
        | "mongo_list_specifications"
        | "mysql_list_specifications"
        | "postgresql_list_specifications"
        | "tables_db_list_specifications"
        | "vectors_db_list_specifications" => {
            numbers("DedicatedDatabaseSpecificationList", &mut value)
        }
        "functions_create_deployment"
        | "functions_create_duplicate_deployment"
        | "functions_create_template_deployment"
        | "functions_create_vcs_deployment"
        | "functions_get_deployment"
        | "functions_update_deployment_status"
        | "sites_create_deployment"
        | "sites_create_duplicate_deployment"
        | "sites_create_template_deployment"
        | "sites_create_vcs_deployment"
        | "sites_get_deployment"
        | "sites_update_deployment_status" => numbers("Deployment", &mut value),
        "functions_list_deployments" | "sites_list_deployments" => {
            numbers("DeploymentList", &mut value)
        }
        "account_create_device" | "account_get_device" => numbers("Device", &mut value),
        "domains_create_record_a"
        | "domains_create_record_aaaa"
        | "domains_create_record_alias"
        | "domains_create_record_caa"
        | "domains_create_record_cname"
        | "domains_create_record_https"
        | "domains_create_record_mx"
        | "domains_create_record_ns"
        | "domains_create_record_srv"
        | "domains_create_record_txt"
        | "domains_get_record"
        | "domains_update_record_a"
        | "domains_update_record_aaaa"
        | "domains_update_record_alias"
        | "domains_update_record_caa"
        | "domains_update_record_cname"
        | "domains_update_record_https"
        | "domains_update_record_mx"
        | "domains_update_record_ns"
        | "domains_update_record_srv"
        | "domains_update_record_txt" => numbers("DnsRecord", &mut value),
        "domains_create_preset_google_workspace"
        | "domains_create_preset_i_cloud"
        | "domains_create_preset_mailgun"
        | "domains_create_preset_outlook"
        | "domains_create_preset_proton_mail"
        | "domains_create_preset_zoho"
        | "domains_get_preset_google_workspace"
        | "domains_get_preset_i_cloud"
        | "domains_get_preset_mailgun"
        | "domains_get_preset_outlook"
        | "domains_get_preset_proton_mail"
        | "domains_get_preset_zoho"
        | "domains_list_records" => numbers("DnsRecordsList", &mut value),
        "databases_create_documents"
        | "databases_create_query"
        | "databases_delete_documents"
        | "databases_list_documents"
        | "databases_update_documents"
        | "databases_upsert_documents"
        | "documents_db_create_documents"
        | "documents_db_create_query"
        | "documents_db_delete_documents"
        | "documents_db_list_documents"
        | "documents_db_update_documents"
        | "documents_db_upsert_documents"
        | "vectors_db_create_documents"
        | "vectors_db_create_query"
        | "vectors_db_delete_documents"
        | "vectors_db_list_documents"
        | "vectors_db_update_documents"
        | "vectors_db_upsert_documents" => numbers("DocumentList", &mut value),
        "domains_create"
        | "domains_get"
        | "domains_update_auto_renewal"
        | "domains_update_nameservers"
        | "domains_update_team"
        | "domains_update_zone"
        | "domains_verify_nameservers" => numbers("Domain", &mut value),
        "domains_get_price" => numbers("DomainPrice", &mut value),
        "domains_list_prices" => numbers("DomainPricesList", &mut value),
        "domains_list_suggestions" => numbers("DomainSuggestionsList", &mut value),
        "domains_list" => numbers("DomainsList", &mut value),
        "project_list_email_templates" => numbers("EmailTemplateList", &mut value),
        "embeddings_create_text_embeddings" => numbers("EmbeddingList", &mut value),
        "project_list_environments" => numbers("EnvironmentList", &mut value),
        "organization_create_escalation"
        | "organization_get_escalation"
        | "organization_update_escalation" => numbers("Escalation", &mut value),
        "organization_list_escalations" => numbers("EscalationList", &mut value),
        "organizations_estimation_create_organization" => numbers("Estimation", &mut value),
        "organizations_estimation_delete_organization" => {
            numbers("EstimationDeleteOrganization", &mut value)
        }
        "organizations_create_plan_estimation" => numbers("EstimationPlanChange", &mut value),
        "organizations_estimation_update_plan" => numbers("EstimationUpdatePlan", &mut value),
        "functions_create_execution" | "functions_get_execution" | "sites_get_log" => {
            numbers("Execution", &mut value)
        }
        "functions_list_executions" | "sites_list_logs" => numbers("ExecutionList", &mut value),
        "storage_create_file" | "storage_get_file" | "storage_update_file" => {
            numbers("File", &mut value)
        }
        "storage_list_files" => numbers("FileList", &mut value),
        "sites_list_frameworks" => numbers("FrameworkList", &mut value),
        "functions_create"
        | "functions_get"
        | "functions_update"
        | "functions_update_function_deployment" => numbers("Function", &mut value),
        "functions_list_frameworks" => numbers("FunctionFrameworkList", &mut value),
        "functions_list" => numbers("FunctionList", &mut value),
        "account_list_identities" | "users_list_identities" => numbers("IdentityList", &mut value),
        "databases_list_indexes" | "documents_db_list_indexes" | "vectors_db_list_indexes" => {
            numbers("IndexList", &mut value)
        }
        "advisor_get_insight" => numbers("Insight", &mut value),
        "advisor_list_insights" => numbers("InsightList", &mut value),
        "vcs_list_installations" => numbers("InstallationList", &mut value),
        "organizations_create_invoice_payment"
        | "organizations_get_invoice"
        | "organizations_validate_invoice" => numbers("Invoice", &mut value),
        "account_list_invoices" | "organizations_list_invoices" => {
            numbers("InvoiceList", &mut value)
        }
        "account_list_keys"
        | "organization_list_keys"
        | "organization_list_project_keys"
        | "project_list_keys" => numbers("KeyList", &mut value),
        "locale_list_languages" => numbers("LanguageList", &mut value),
        "locale_list_codes" => numbers("LocaleCodeList", &mut value),
        "organization_list_memberships" | "teams_list_memberships" | "users_list_memberships" => {
            numbers("MembershipList", &mut value)
        }
        "messaging_create_email"
        | "messaging_create_push"
        | "messaging_create_sms"
        | "messaging_get_message"
        | "messaging_update_email"
        | "messaging_update_push"
        | "messaging_update_sms" => numbers("Message", &mut value),
        "messaging_list_messages" => numbers("MessageList", &mut value),
        "migrations_list" => numbers("MigrationList", &mut value),
        "migrations_get_appwrite_report"
        | "migrations_get_firebase_report"
        | "migrations_get_n_host_report"
        | "migrations_get_supabase_report" => numbers("MigrationReport", &mut value),
        "project_list_mock_phones" => numbers("MockNumberList", &mut value),
        "monitors_create_dns_monitor"
        | "monitors_create_http_monitor"
        | "monitors_create_smtp_monitor"
        | "monitors_create_tcp_monitor"
        | "monitors_create_usage_monitor"
        | "monitors_get"
        | "monitors_update_dns_monitor"
        | "monitors_update_http_monitor"
        | "monitors_update_smtp_monitor"
        | "monitors_update_tcp_monitor"
        | "monitors_update_usage_monitor"
        | "organizations_get_monitor" => numbers("Monitor", &mut value),
        "monitors_list" | "organizations_list_monitors" => numbers("MonitorList", &mut value),
        "notifications_list" => numbers("NotificationList", &mut value),
        "project_list_o_auth2_providers" => numbers("OAuth2ProviderList", &mut value),
        "account_list_consents" => numbers("Oauth2ConsentList", &mut value),
        "account_list_consent_tokens" => numbers("Oauth2ConsentTokenList", &mut value),
        "oauth2_create_device_authorization" => numbers("Oauth2DeviceAuthorization", &mut value),
        "oauth2_create_grant" | "oauth2_get_grant" => numbers("Oauth2Grant", &mut value),
        "oauth2_list_organizations" => numbers("Oauth2OrganizationList", &mut value),
        "oauth2_create_par" => numbers("Oauth2PAR", &mut value),
        "oauth2_list_projects" => numbers("Oauth2ProjectList", &mut value),
        "apps_create_installation_token" | "oauth2_create_token" => {
            numbers("Oauth2Token", &mut value)
        }
        "console_create_program_membership"
        | "organization_get"
        | "organization_update"
        | "organizations_delete_backup_payment_method"
        | "organizations_delete_default_payment_method"
        | "organizations_set_backup_payment_method"
        | "organizations_set_billing_address"
        | "organizations_set_billing_email"
        | "organizations_set_billing_tax_id"
        | "organizations_set_default_payment_method"
        | "organizations_update_budget"
        | "organizations_update_plan"
        | "organizations_update_review_credits"
        | "organizations_validate_payment" => numbers("Organization", &mut value),
        "organizations_list" => numbers("OrganizationList", &mut value),
        "account_list_passkeys" | "users_list_passkeys" => numbers("PasskeyList", &mut value),
        "account_list_payment_methods" => numbers("PaymentMethodList", &mut value),
        "locale_list_countries_phones" => numbers("PhoneList", &mut value),
        "project_list_platforms" => numbers("PlatformList", &mut value),
        "project_list_policies" => numbers("PolicyList", &mut value),
        "project_update_password_strength_policy" => numbers("PolicyPasswordStrength", &mut value),
        "console_list_postgres_extensions" => numbers("PostgresExtensionList", &mut value),
        "presences_list" => numbers("PresenceList", &mut value),
        "organization_create_project"
        | "organization_get_project"
        | "organization_update_project"
        | "organization_update_project_transfer_status"
        | "project_get"
        | "project_update_account_devices_policy"
        | "project_update_auth_method"
        | "project_update_deny_aliased_email_policy"
        | "project_update_deny_corporate_email_policy"
        | "project_update_deny_disposable_email_policy"
        | "project_update_deny_free_email_policy"
        | "project_update_deny_realtime_guests_policy"
        | "project_update_labels"
        | "project_update_ldap"
        | "project_update_membership_privacy_policy"
        | "project_update_mfa_factors_policy"
        | "project_update_o_auth2_server"
        | "project_update_passkey_policy"
        | "project_update_password_dictionary_policy"
        | "project_update_password_history_policy"
        | "project_update_password_personal_data_policy"
        | "project_update_password_pwned_policy"
        | "project_update_password_rotation_policy"
        | "project_update_protocol"
        | "project_update_service"
        | "project_update_session_alert_policy"
        | "project_update_session_duration_policy"
        | "project_update_session_invalidation_policy"
        | "project_update_session_limit_policy"
        | "project_update_smtp"
        | "project_update_user_limit_policy"
        | "projects_update_team" => numbers("Project", &mut value),
        "organization_list_projects" => numbers("ProjectList", &mut value),
        "messaging_list_providers" => numbers("ProviderList", &mut value),
        "proxy_create_api_rule"
        | "proxy_create_function_rule"
        | "proxy_create_redirect_rule"
        | "proxy_create_site_rule"
        | "proxy_create_smtp_rule"
        | "proxy_get_rule"
        | "proxy_update_function_rule"
        | "proxy_update_redirect_rule"
        | "proxy_update_rule_status"
        | "proxy_update_site_rule" => numbers("ProxyRule", &mut value),
        "proxy_list_rules" => numbers("ProxyRuleList", &mut value),
        "advisor_get_report" => numbers("Report", &mut value),
        "advisor_list_reports" => numbers("ReportList", &mut value),
        "tokens_list" => numbers("ResourceTokenList", &mut value),
        "tables_db_create_query"
        | "tables_db_create_rows"
        | "tables_db_delete_rows"
        | "tables_db_list_rows"
        | "tables_db_update_rows"
        | "tables_db_upsert_rows" => numbers("RowList", &mut value),
        "functions_list_runtimes" => numbers("RuntimeList", &mut value),
        "logs_list" => numbers("RuntimeLogList", &mut value),
        "sandboxes_create" | "sandboxes_get" | "sandboxes_update_status" => {
            numbers("Sandbox", &mut value)
        }
        "sandboxes_create_execution" => numbers("SandboxExecution", &mut value),
        "sandboxes_create_file" => numbers("SandboxFile", &mut value),
        "sandboxes_list_files" => numbers("SandboxFileList", &mut value),
        "sandboxes_list" => numbers("SandboxList", &mut value),
        "sandboxes_list_ports" => numbers("SandboxPortList", &mut value),
        "sandboxes_create_process" | "sandboxes_get_process" | "sandboxes_update_process_size" => {
            numbers("SandboxProcess", &mut value)
        }
        "sandboxes_list_processes" => numbers("SandboxProcessList", &mut value),
        "sandboxes_get_process_output" => numbers("SandboxProcessOutput", &mut value),
        "projects_list_schedules" => numbers("ScheduleList", &mut value),
        "account_list_sessions" | "users_list_sessions" => numbers("SessionList", &mut value),
        "sites_create"
        | "sites_get"
        | "sites_update"
        | "sites_update_analytics"
        | "sites_update_site_deployment" => numbers("Site", &mut value),
        "sites_list" => numbers("SiteList", &mut value),
        "functions_list_specifications" | "sites_list_specifications" => {
            numbers("SpecificationList", &mut value)
        }
        "teams_list_sso_domains" => numbers("SsoDomainList", &mut value),
        "teams_list_sso_providers" => numbers("SsoProviderList", &mut value),
        "account_list_sso_providers" => numbers("SsoSignInProviderList", &mut value),
        "projects_list_stages" => numbers("StageList", &mut value),
        "messaging_create_subscriber" | "messaging_get_subscriber" => {
            numbers("Subscriber", &mut value)
        }
        "messaging_list_subscribers" => numbers("SubscriberList", &mut value),
        "tables_db_create_table" | "tables_db_get_table" | "tables_db_update_table" => {
            numbers("Table", &mut value)
        }
        "tables_db_list_tables" => numbers("TableList", &mut value),
        "messaging_list_targets" | "users_list_targets" => numbers("TargetList", &mut value),
        "avatars_update_team_photo"
        | "teams_create"
        | "teams_get"
        | "teams_update_name"
        | "teams_update_sso_required" => numbers("Team", &mut value),
        "teams_list" => numbers("TeamList", &mut value),
        "functions_get_template" => numbers("TemplateFunction", &mut value),
        "functions_list_templates" => numbers("TemplateFunctionList", &mut value),
        "sites_get_template" => numbers("TemplateSite", &mut value),
        "sites_list_templates" => numbers("TemplateSiteList", &mut value),
        "messaging_create_topic" | "messaging_get_topic" | "messaging_update_topic" => {
            numbers("Topic", &mut value)
        }
        "messaging_list_topics" => numbers("TopicList", &mut value),
        "databases_create_operations"
        | "databases_create_transaction"
        | "databases_get_transaction"
        | "databases_update_transaction"
        | "documents_db_create_transaction"
        | "documents_db_get_transaction"
        | "documents_db_update_transaction"
        | "tables_db_create_operations"
        | "tables_db_create_transaction"
        | "tables_db_get_transaction"
        | "tables_db_update_transaction"
        | "vectors_db_create_operations"
        | "vectors_db_create_transaction"
        | "vectors_db_get_transaction"
        | "vectors_db_update_transaction" => numbers("Transaction", &mut value),
        "databases_list_transactions"
        | "documents_db_list_transactions"
        | "tables_db_list_transactions"
        | "vectors_db_list_transactions" => numbers("TransactionList", &mut value),
        "organization_list_project_transfers" => numbers("TransferList", &mut value),
        "apps_get_usage" => numbers("UsageApp", &mut value),
        "usage_list_events" => numbers("UsageEventList", &mut value),
        "usage_list_gauges" => numbers("UsageGaugeList", &mut value),
        "organizations_get_usage" => numbers("UsageOrganization", &mut value),
        "presences_get_usage" => numbers("UsagePresence", &mut value),
        "users_get_usage" => numbers("UsageUsers", &mut value),
        "account_create"
        | "account_get"
        | "account_update_email"
        | "account_update_mfa"
        | "account_update_mfa_authenticator"
        | "account_update_name"
        | "account_update_password"
        | "account_update_phone"
        | "account_update_prefs"
        | "account_update_status"
        | "users_create"
        | "users_create_argon2_user"
        | "users_create_bcrypt_user"
        | "users_create_md5_user"
        | "users_create_ph_pass_user"
        | "users_create_scrypt_modified_user"
        | "users_create_scrypt_user"
        | "users_create_sha_user"
        | "users_get"
        | "users_update_email"
        | "users_update_email_verification"
        | "users_update_impersonator"
        | "users_update_labels"
        | "users_update_mfa"
        | "users_update_name"
        | "users_update_password"
        | "users_update_phone"
        | "users_update_phone_verification"
        | "users_update_status" => numbers("User", &mut value),
        "users_list" => numbers("UserList", &mut value),
        "functions_list_variables" | "project_list_variables" | "sites_list_variables" => {
            numbers("VariableList", &mut value)
        }
        "vcs_get_repository_contents" => numbers("VcsContentList", &mut value),
        "vcs_list_namespaces" => numbers("VcsNamespaceList", &mut value),
        "vectors_db_create_collection"
        | "vectors_db_get_collection"
        | "vectors_db_update_collection" => numbers("VectorsdbCollection", &mut value),
        "vectors_db_list_collections" => numbers("VectorsdbCollectionList", &mut value),
        "videos_create" | "videos_get" | "videos_update" => numbers("Video", &mut value),
        "videos_create_caption" | "videos_update_caption" => numbers("VideoCaption", &mut value),
        "videos_list_captions" => numbers("VideoCaptionList", &mut value),
        "videos_list_codecs" => numbers("VideoCodecList", &mut value),
        "videos_list" => numbers("VideoList", &mut value),
        "project_create_video_profile"
        | "project_get_video_profile"
        | "project_update_video_profile" => numbers("VideoProfile", &mut value),
        "project_list_video_profiles" => numbers("VideoProfileList", &mut value),
        "videos_create_rendition" | "videos_get_rendition" => numbers("VideoRendition", &mut value),
        "videos_list_renditions" => numbers("VideoRenditionList", &mut value),
        "waf_create_bypass_rule" | "waf_update_bypass_rule" => numbers("WafRuleBypass", &mut value),
        "waf_create_challenge_rule" | "waf_update_challenge_rule" => {
            numbers("WafRuleChallenge", &mut value)
        }
        "waf_create_deny_rule" | "waf_update_deny_rule" => numbers("WafRuleDeny", &mut value),
        "waf_list_rules" => numbers("WafRuleList", &mut value),
        "waf_create_rate_limit_rule" | "waf_update_rate_limit_rule" => {
            numbers("WafRuleRateLimit", &mut value)
        }
        "waf_create_redirect_rule" | "waf_update_redirect_rule" => {
            numbers("WafRuleRedirect", &mut value)
        }
        "webhooks_create" | "webhooks_get" | "webhooks_update" | "webhooks_update_secret" => {
            numbers("Webhook", &mut value)
        }
        "webhooks_list" => numbers("WebhookList", &mut value),
        _ => (),
    }
    Ok(value)
}
fn numbers(name: &str, v: &mut V) {
    if let Some(items) = v.as_array_mut() {
        for item in items {
            numbers(name, item)
        }
        return;
    }
    let Some(obj) = v.as_object_mut() else { return };
    match name {
        "Account" => {
            if let Some(field) = obj.get_mut("prefs") {
                numbers("Preferences", field)
            }
            if let Some(field) = obj.get_mut("targets") {
                numbers("Target", field)
            }
        }
        "ActivityEventList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("events") {
                numbers("ActivityEvent", field)
            }
        }
        "AdditionalResource" => {
            if let Some(field) = obj.get_mut("value")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
        }
        "Addon" => {
            if let Some(field) = obj.get_mut("currentValue")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
        }
        "AddonList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("addons") {
                numbers("Addon", field)
            }
        }
        "AddonPrice" => {
            if let Some(field) = obj.get_mut("remainingDays")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("totalCycleDays")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
        }
        "AffiliateLinkList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("links") {
                numbers("AffiliateLink", field)
            }
        }
        "AffiliateReferralList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("referrals") {
                numbers("AffiliateReferral", field)
            }
        }
        "AffiliateRewardList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("rewards") {
                numbers("AffiliateReward", field)
            }
        }
        "AggregationBreakdown" => {
            if let Some(field) = obj.get_mut("amount")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("resources") {
                numbers("UsageResources", field)
            }
        }
        "AggregationTeam" => {
            if let Some(field) = obj.get_mut("usageStorage")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("usageTotalStorage")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("usageFilesStorage")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("usageDeploymentsStorage")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("usageBuildsStorage")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("usageDatabasesStorage")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("usageFunctionsStorage")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("usageSitesStorage")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("usageVideosStorage")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("usageUsers")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("usageExecutions")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("usageBandwidth")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("usageRealtime")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("usageRealtimeMessages")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("usageRealtimeBandwidth")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("additionalMembers")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("additionalMemberAmount")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("additionalStorageAmount")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("additionalUsersAmount")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("additionalExecutionsAmount")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("additionalBandwidthAmount")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("additionalRealtimeAmount")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("amount")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("breakdown") {
                numbers("AggregationBreakdown", field)
            }
            if let Some(field) = obj.get_mut("resources") {
                numbers("UsageResources", field)
            }
        }
        "AggregationTeamList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("aggregations") {
                numbers("AggregationTeam", field)
            }
        }
        "Alert" => {
            if let Some(field) = obj.get_mut("escalationStep")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("escalationRound")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("notifications")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
        }
        "AlertList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("alerts") {
                numbers("Alert", field)
            }
        }
        "AlgoArgon2" => {
            if let Some(field) = obj.get_mut("memoryCost")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("timeCost")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("threads")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
        }
        "AlgoScrypt" => {
            if let Some(field) = obj.get_mut("costCpu")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("costMemory")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("costParallel")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("length")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
        }
        "AnalyticsAnnotationList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("annotations") {
                numbers("AnalyticsAnnotation", field)
            }
        }
        "AnalyticsGoalList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("goals") {
                numbers("AnalyticsGoal", field)
            }
        }
        "AnalyticsMetric" => {
            if let Some(field) = obj.get_mut("visitors")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("sessions")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("events")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
        }
        "AnalyticsMetricList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("metrics") {
                numbers("AnalyticsMetric", field)
            }
        }
        "AnalyticsPropertyList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("properties") {
                numbers("AnalyticsProperty", field)
            }
        }
        "App" => {
            if let Some(field) = obj.get_mut("installs")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("secrets") {
                numbers("AppSecret", field)
            }
        }
        "AppInstallationList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("installations") {
                numbers("AppInstallation", field)
            }
        }
        "AppKeyList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("keys") {
                numbers("AppKey", field)
            }
        }
        "AppScopeList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("scopes") {
                numbers("AppScope", field)
            }
        }
        "AppSecretList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("secrets") {
                numbers("AppSecret", field)
            }
        }
        "AppsList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("apps") {
                numbers("App", field)
            }
        }
        "AttributeList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
        }
        "AttributeString" => {
            if let Some(field) = obj.get_mut("size")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
        }
        "AttributeVarchar" => {
            if let Some(field) = obj.get_mut("size")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
        }
        "AttributeVector" => {
            if let Some(field) = obj.get_mut("size")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
        }
        "BackupArchiveList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("archives") {
                numbers("BackupArchive", field)
            }
        }
        "BackupPolicy" => {
            if let Some(field) = obj.get_mut("retention")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
        }
        "BackupPolicyList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("policies") {
                numbers("BackupPolicy", field)
            }
        }
        "BackupRestorationList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("restorations") {
                numbers("BackupRestoration", field)
            }
        }
        "BillingAddressList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("billingAddresses") {
                numbers("BillingAddress", field)
            }
        }
        "BillingPlan" => {
            if let Some(field) = obj.get_mut("order")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("trial")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("bandwidth")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("storage")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("imageTransformations")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("screenshotsGenerated")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("reviewCredits")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("webhooks")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("wafRules")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("environments")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("projects")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("platforms")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("users")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("teams")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("databases")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("databasesReads")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("databasesWrites")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("databasesBatchSize")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("buckets")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("fileSize")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("functions")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("sites")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("executions")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("executionsRetentionCount")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("GBHours")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("realtime")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("realtimeMessages")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("messages")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("topics")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("authPhone")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("domains")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("analyticsProperties")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("usageLogs")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("projectInactivityDays")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("alertLimit")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("monitors")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("probes")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("alertInterval")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("probeInterval")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("escalations")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("escalationSteps")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("alertRetention")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("usage") {
                numbers("UsageBillingPlan", field)
            }
            if let Some(field) = obj.get_mut("addons") {
                numbers("BillingPlanAddon", field)
            }
            if let Some(field) = obj.get_mut("supportedAddons") {
                numbers("BillingPlanSupportedAddons", field)
            }
            if let Some(field) = obj.get_mut("deploymentSize")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("buildSize")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("functionsIntervalMinimum")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("limits") {
                numbers("BillingPlanLimits", field)
            }
            if let Some(field) = obj.get_mut("program") {
                numbers("Program", field)
            }
            if let Some(field) = obj.get_mut("dedicatedDatabases") {
                numbers("BillingPlanDedicatedDatabaseLimits", field)
            }
        }
        "BillingPlanAddon" => {
            if let Some(field) = obj.get_mut("seats") {
                numbers("BillingPlanAddonDetails", field)
            }
            if let Some(field) = obj.get_mut("projects") {
                numbers("BillingPlanAddonDetails", field)
            }
            if let Some(field) = obj.get_mut("probes") {
                numbers("BillingPlanAddonDetails", field)
            }
            if let Some(field) = obj.get_mut("responders") {
                numbers("BillingPlanAddonDetails", field)
            }
        }
        "BillingPlanAddonDetails" => {
            if let Some(field) = obj.get_mut("planIncluded")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("limit")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("value")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
        }
        "BillingPlanList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("plans") {
                numbers("BillingPlan", field)
            }
        }
        "BranchList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("branches") {
                numbers("Branch", field)
            }
        }
        "Bucket" => {
            if let Some(field) = obj.get_mut("maximumFileSize")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("totalSize")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
        }
        "BucketList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("buckets") {
                numbers("Bucket", field)
            }
        }
        "Campaign" => {
            if let Some(field) = obj.get_mut("reviews") {
                numbers("CampaignReview", field)
            }
        }
        "Collection" => {
            if let Some(field) = obj.get_mut("indexes") {
                numbers("Index", field)
            }
            if let Some(field) = obj.get_mut("bytesMax")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("bytesUsed")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
        }
        "CollectionList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("collections") {
                numbers("Collection", field)
            }
        }
        "ColumnIndexList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("indexes") {
                numbers("ColumnIndex", field)
            }
        }
        "ColumnList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
        }
        "ColumnString" => {
            if let Some(field) = obj.get_mut("size")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
        }
        "ColumnVarchar" => {
            if let Some(field) = obj.get_mut("size")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
        }
        "ConsoleKeyScopeList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("scopes") {
                numbers("ConsoleKeyScope", field)
            }
        }
        "ConsoleOAuth2Provider" => {
            if let Some(field) = obj.get_mut("parameters") {
                numbers("ConsoleOAuth2ProviderParameter", field)
            }
        }
        "ConsoleOAuth2ProviderList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("oAuth2Providers") {
                numbers("ConsoleOAuth2Provider", field)
            }
        }
        "ConsoleOAuth2ProviderParameter" => {
            if let Some(field) = obj.get_mut("max")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
        }
        "ConsoleRegionList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("regions") {
                numbers("ConsoleRegion", field)
            }
        }
        "ConsoleVariables" => {
            if let Some(field) = obj.get_mut("_APP_COMPUTE_BUILD_TIMEOUT")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("_APP_STORAGE_LIMIT")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("_APP_COMPUTE_SIZE_LIMIT")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("maxIndexLength")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
        }
        "ContinentList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("continents") {
                numbers("Continent", field)
            }
        }
        "CountryList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("countries") {
                numbers("Country", field)
            }
        }
        "Coupon" => {
            if let Some(field) = obj.get_mut("validity")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
        }
        "CreditAvailable" => {
            if let Some(field) = obj.get_mut("available")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
        }
        "CreditList" => {
            if let Some(field) = obj.get_mut("credits") {
                numbers("Credit", field)
            }
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
        }
        "Currency" => {
            if let Some(field) = obj.get_mut("decimalDigits")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
        }
        "CurrencyList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("currencies") {
                numbers("Currency", field)
            }
        }
        "Database" => {
            if let Some(field) = obj.get_mut("policies") {
                numbers("BackupPolicy", field)
            }
            if let Some(field) = obj.get_mut("archives") {
                numbers("BackupArchive", field)
            }
        }
        "DatabaseList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("databases") {
                numbers("Database", field)
            }
        }
        "DatabaseMigration" => {
            if let Some(field) = obj.get_mut("attempt")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("lagDocuments")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("changelogWatermark")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
        }
        "DatabaseMigrationList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("migrations") {
                numbers("DatabaseMigration", field)
            }
        }
        "DatabaseStatus" => {
            if let Some(field) = obj.get_mut("uptime")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("connections") {
                numbers("DatabaseStatusConnections", field)
            }
            if let Some(field) = obj.get_mut("syncAcknowledgements")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("syncStandbyCount")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("replicas") {
                numbers("DatabaseStatusReplica", field)
            }
            if let Some(field) = obj.get_mut("volumes") {
                numbers("DatabaseStatusVolume", field)
            }
        }
        "DatabaseStatusConnections" => {
            if let Some(field) = obj.get_mut("current")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("max")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
        }
        "DatabaseStatusReplica" => {
            if let Some(field) = obj.get_mut("index")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
        }
        "DedicatedDatabase" => {
            if let Some(field) = obj.get_mut("idleTimeoutMinutes")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("cpu")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("memory")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("storage")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("storageTargetGb")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("storageMaxGb")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("replicas")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("networkMaxConnections")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("networkIdleTimeoutSeconds")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("pitrRetentionDays")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("storageAutoscalingThresholdPercent")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("storageAutoscalingMaxGb")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("maintenanceWindowHourUtc")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("sqlApiMaxRows")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("sqlApiMaxBytes")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("sqlApiTimeoutSeconds")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
        }
        "DedicatedDatabaseBackup" => {
            if let Some(field) = obj.get_mut("sizeBytes")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
        }
        "DedicatedDatabaseBackupList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("backups") {
                numbers("DedicatedDatabaseBackup", field)
            }
        }
        "DedicatedDatabaseBranch" => {
            if let Some(field) = obj.get_mut("expiresAt")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
        }
        "DedicatedDatabaseBranchList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("branches") {
                numbers("DedicatedDatabaseBranch", field)
            }
        }
        "DedicatedDatabaseExecution" => {
            if let Some(field) = obj.get_mut("rowCount")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("columns") {
                numbers("DedicatedDatabaseExecutionColumn", field)
            }
            if let Some(field) = obj.get_mut("durationMs")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("bytes")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
        }
        "DedicatedDatabaseExtensions" => {
            if let Some(field) = obj.get_mut("metadata") {
                numbers("PostgresExtension", field)
            }
        }
        "DedicatedDatabaseList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("databases") {
                numbers("DedicatedDatabase", field)
            }
        }
        "DedicatedDatabaseOperation" => {
            if let Some(field) = obj.get_mut("attempts")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
        }
        "DedicatedDatabaseOperationList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("operations") {
                numbers("DedicatedDatabaseOperation", field)
            }
        }
        "DedicatedDatabasePooler" => {
            if let Some(field) = obj.get_mut("maxConnections")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("defaultPoolSize")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("port")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
        }
        "DedicatedDatabaseReplicas" => {
            if let Some(field) = obj.get_mut("replicas")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("syncAcknowledgements")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("syncStandbyCount")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("members") {
                numbers("DedicatedDatabaseMember", field)
            }
        }
        "DedicatedDatabaseRestorationList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("restorations") {
                numbers("DedicatedDatabaseRestoration", field)
            }
        }
        "DedicatedDatabaseSpecification" => {
            if let Some(field) = obj.get_mut("cpu")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("memory")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("maxConnections")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("includedStorage")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("includedBandwidth")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
        }
        "DedicatedDatabaseSpecificationList" => {
            if let Some(field) = obj.get_mut("specifications") {
                numbers("DedicatedDatabaseSpecification", field)
            }
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
        }
        "Deployment" => {
            if let Some(field) = obj.get_mut("sourceSize")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("buildSize")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("totalSize")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("buildDuration")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
        }
        "DeploymentList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("deployments") {
                numbers("Deployment", field)
            }
        }
        "DetectionFramework" => {
            if let Some(field) = obj.get_mut("variables") {
                numbers("DetectionVariable", field)
            }
        }
        "DetectionRuntime" => {
            if let Some(field) = obj.get_mut("variables") {
                numbers("DetectionVariable", field)
            }
        }
        "Device" => {
            if let Some(field) = obj.get_mut("sessions") {
                numbers("Session", field)
            }
        }
        "DnsRecord" => {
            if let Some(field) = obj.get_mut("ttl")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("priority")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("weight")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("port")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
        }
        "DnsRecordsList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("dnsRecords") {
                numbers("DnsRecord", field)
            }
        }
        "DocumentList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("documents") {
                numbers("Document", field)
            }
        }
        "Domain" => {
            if let Some(field) = obj.get_mut("renewalPrice")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("dnsRecords") {
                numbers("DnsRecord", field)
            }
        }
        "DomainPrice" => {
            if let Some(field) = obj.get_mut("periodYears")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("renewalPeriodYears")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
        }
        "DomainPricesList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("prices") {
                numbers("DomainPrice", field)
            }
        }
        "DomainSuggestionsList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("suggestions") {
                numbers("DomainSuggestion", field)
            }
        }
        "DomainsList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("domains") {
                numbers("Domain", field)
            }
        }
        "EmailTemplateList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("templates") {
                numbers("EmailTemplate", field)
            }
        }
        "Embedding" => {
            if let Some(field) = obj.get_mut("dimension")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
        }
        "EmbeddingList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("embeddings") {
                numbers("Embedding", field)
            }
        }
        "EnvironmentList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("environments") {
                numbers("Environment", field)
            }
        }
        "Escalation" => {
            if let Some(field) = obj.get_mut("steps") {
                numbers("EscalationStep", field)
            }
            if let Some(field) = obj.get_mut("repeat")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
        }
        "EscalationList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("escalations") {
                numbers("Escalation", field)
            }
        }
        "EscalationStep" => {
            if let Some(field) = obj.get_mut("delay")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
        }
        "Estimation" => {
            if let Some(field) = obj.get_mut("items") {
                numbers("EstimationItem", field)
            }
            if let Some(field) = obj.get_mut("discounts") {
                numbers("EstimationItem", field)
            }
            if let Some(field) = obj.get_mut("trialDays")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
        }
        "EstimationDeleteOrganization" => {
            if let Some(field) = obj.get_mut("unpaidInvoices") {
                numbers("Invoice", field)
            }
        }
        "EstimationPlanChange" => {
            if let Some(field) = obj.get_mut("estimation") {
                numbers("PlanChangeEstimationDetails", field)
            }
            if let Some(field) = obj.get_mut("limits") {
                numbers("PlanChangeLimits", field)
            }
        }
        "EstimationUpdatePlan" => {
            if let Some(field) = obj.get_mut("items") {
                numbers("EstimationItem", field)
            }
            if let Some(field) = obj.get_mut("discounts") {
                numbers("EstimationItem", field)
            }
            if let Some(field) = obj.get_mut("trialDays")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
        }
        "Execution" => {
            if let Some(field) = obj.get_mut("requestHeaders") {
                numbers("Headers", field)
            }
            if let Some(field) = obj.get_mut("responseStatusCode")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("responseHeaders") {
                numbers("Headers", field)
            }
        }
        "ExecutionList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("executions") {
                numbers("Execution", field)
            }
        }
        "File" => {
            if let Some(field) = obj.get_mut("sizeOriginal")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("sizeActual")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("chunksTotal")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("chunksUploaded")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
        }
        "FileList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("files") {
                numbers("File", field)
            }
        }
        "Framework" => {
            if let Some(field) = obj.get_mut("adapters") {
                numbers("FrameworkAdapter", field)
            }
        }
        "FrameworkList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("frameworks") {
                numbers("Framework", field)
            }
        }
        "Function" => {
            if let Some(field) = obj.get_mut("deploymentRetention")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("vars") {
                numbers("Variable", field)
            }
            if let Some(field) = obj.get_mut("timeout")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
        }
        "FunctionFrameworkList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("frameworks") {
                numbers("FunctionFramework", field)
            }
        }
        "FunctionList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("functions") {
                numbers("Function", field)
            }
        }
        "IdentityList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("identities") {
                numbers("Identity", field)
            }
        }
        "IndexList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("indexes") {
                numbers("Index", field)
            }
        }
        "Insight" => {
            if let Some(field) = obj.get_mut("ctas") {
                numbers("InsightCTA", field)
            }
        }
        "InsightList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("insights") {
                numbers("Insight", field)
            }
        }
        "InstallationList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("installations") {
                numbers("Installation", field)
            }
        }
        "Invoice" => {
            if let Some(field) = obj.get_mut("items") {
                numbers("InvoiceItem", field)
            }
            if let Some(field) = obj.get_mut("usage") {
                numbers("UsageResources", field)
            }
        }
        "InvoiceItem" => {
            if let Some(field) = obj.get_mut("amount")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
        }
        "InvoiceList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("invoices") {
                numbers("Invoice", field)
            }
        }
        "KeyList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("keys") {
                numbers("Key", field)
            }
        }
        "LanguageList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("languages") {
                numbers("Language", field)
            }
        }
        "LocaleCodeList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("localeCodes") {
                numbers("LocaleCode", field)
            }
        }
        "MembershipList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("memberships") {
                numbers("Membership", field)
            }
        }
        "Message" => {
            if let Some(field) = obj.get_mut("deliveredTotal")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
        }
        "MessageList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("messages") {
                numbers("Message", field)
            }
        }
        "Metric" => {
            if let Some(field) = obj.get_mut("value")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
        }
        "MigrationList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("migrations") {
                numbers("Migration", field)
            }
        }
        "MigrationReport" => {
            if let Some(field) = obj.get_mut("user")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("team")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("membership")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("database")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("row")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("file")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("bucket")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("function")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("platform")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("api-key")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("project-variable")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("webhook")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("auth-methods")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("project-protocols")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("project-labels")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("project-preferences")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("project-services")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("policies")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("smtp")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("rule")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("project-email-template")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("project-environment")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("site")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("provider")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("topic")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("subscriber")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("message")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("size")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("oauth2-provider")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("backup-policy")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
        }
        "MockNumberList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("mockNumbers") {
                numbers("MockNumber", field)
            }
        }
        "Monitor" => {
            if let Some(field) = obj.get_mut("window")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("cooldown")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("interval")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("timeout")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("port")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
        }
        "MonitorList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("monitors") {
                numbers("Monitor", field)
            }
        }
        "NotificationList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("notifications") {
                numbers("Notification", field)
            }
        }
        "OAuth2ProviderList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
        }
        "Oauth2ConsentList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("consents") {
                numbers("Oauth2Consent", field)
            }
        }
        "Oauth2ConsentTokenList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("tokens") {
                numbers("Oauth2ConsentToken", field)
            }
        }
        "Oauth2DeviceAuthorization" => {
            if let Some(field) = obj.get_mut("expires_in")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("interval")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
        }
        "Oauth2Grant" => {
            if let Some(field) = obj.get_mut("authTime")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
        }
        "Oauth2OrganizationList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("organizations") {
                numbers("Oauth2Organization", field)
            }
        }
        "Oauth2PAR" => {
            if let Some(field) = obj.get_mut("expires_in")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
        }
        "Oauth2ProjectList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("projects") {
                numbers("Oauth2Project", field)
            }
        }
        "Oauth2Token" => {
            if let Some(field) = obj.get_mut("expires_in")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
        }
        "Organization" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("prefs") {
                numbers("Preferences", field)
            }
            if let Some(field) = obj.get_mut("billingPlanDetails") {
                numbers("BillingPlan", field)
            }
            if let Some(field) = obj.get_mut("billingLimits") {
                numbers("BillingLimits", field)
            }
        }
        "OrganizationList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("teams") {
                numbers("Organization", field)
            }
        }
        "PasskeyList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("passkeys") {
                numbers("Passkey", field)
            }
        }
        "PaymentMethodList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("paymentMethods") {
                numbers("PaymentMethod", field)
            }
        }
        "PhoneList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("phones") {
                numbers("Phone", field)
            }
        }
        "PlanChangeLimits" => {
            if let Some(field) = obj.get_mut("projects") {
                numbers("PlanChangeResourceCompliance", field)
            }
            if let Some(field) = obj.get_mut("members") {
                numbers("PlanChangeResourceCompliance", field)
            }
            if let Some(field) = obj.get_mut("domains") {
                numbers("PlanChangeResourceCompliance", field)
            }
            if let Some(field) = obj.get_mut("probes") {
                numbers("PlanChangeResourceCompliance", field)
            }
            if let Some(field) = obj.get_mut("escalations") {
                numbers("PlanChangeResourceCompliance", field)
            }
            if let Some(field) = obj.get_mut("nonCompliantProjects")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("projectCompliance") {
                numbers("PlanChangeProjectCompliance", field)
            }
        }
        "PlanChangeProjectCompliance" => {
            if let Some(field) = obj.get_mut("resources") {
                numbers("PlanChangeResourceCompliance", field)
            }
        }
        "PlanChangeResourceCompliance" => {
            if let Some(field) = obj.get_mut("currentUsage")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("limit")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("excess")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
        }
        "PlatformList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
        }
        "PolicyList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
        }
        "PolicyPasswordHistory" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
        }
        "PolicyPasswordRotation" => {
            if let Some(field) = obj.get_mut("maxAge")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
        }
        "PolicyPasswordStrength" => {
            if let Some(field) = obj.get_mut("min")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
        }
        "PolicySessionDuration" => {
            if let Some(field) = obj.get_mut("duration")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
        }
        "PolicySessionLimit" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
        }
        "PolicyUserLimit" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
        }
        "PostgresExtensionList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("extensions") {
                numbers("PostgresExtension", field)
            }
        }
        "PresenceList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("presences") {
                numbers("Presence", field)
            }
        }
        "Project" => {
            if let Some(field) = obj.get_mut("smtpPort")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("ldapPort")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("ldapTimeout")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("pingCount")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("prefs") {
                numbers("Preferences", field)
            }
            if let Some(field) = obj.get_mut("authMethods") {
                numbers("ProjectAuthMethod", field)
            }
            if let Some(field) = obj.get_mut("services") {
                numbers("ProjectService", field)
            }
            if let Some(field) = obj.get_mut("protocols") {
                numbers("ProjectProtocol", field)
            }
            if let Some(field) = obj.get_mut("blocks") {
                numbers("Block", field)
            }
            if let Some(field) = obj.get_mut("billingLimits") {
                numbers("BillingLimits", field)
            }
        }
        "ProjectList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("projects") {
                numbers("Project", field)
            }
        }
        "ProviderList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("providers") {
                numbers("Provider", field)
            }
        }
        "ProviderRepositoryFrameworkList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("frameworkProviderRepositories") {
                numbers("ProviderRepositoryFramework", field)
            }
        }
        "ProviderRepositoryRuntimeList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("runtimeProviderRepositories") {
                numbers("ProviderRepositoryRuntime", field)
            }
        }
        "ProxyRule" => {
            if let Some(field) = obj.get_mut("redirectStatusCode")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("records") {
                numbers("ProxyRuleRecord", field)
            }
        }
        "ProxyRuleList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("rules") {
                numbers("ProxyRule", field)
            }
        }
        "ProxyRuleRecord" => {
            if let Some(field) = obj.get_mut("regions") {
                numbers("ProxyRuleRecordRegion", field)
            }
        }
        "Report" => {
            if let Some(field) = obj.get_mut("insights") {
                numbers("Insight", field)
            }
        }
        "ReportList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("reports") {
                numbers("Report", field)
            }
        }
        "ResourceTokenList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("tokens") {
                numbers("ResourceToken", field)
            }
        }
        "RowList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("rows") {
                numbers("Row", field)
            }
        }
        "RuntimeList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("runtimes") {
                numbers("Runtime", field)
            }
        }
        "RuntimeLogList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("logs") {
                numbers("RuntimeLog", field)
            }
        }
        "Sandbox" => {
            if let Some(field) = obj.get_mut("timeout")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("idleTimeout")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("storage")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
        }
        "SandboxExecution" => {
            if let Some(field) = obj.get_mut("exitCode")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
        }
        "SandboxFile" => {
            if let Some(field) = obj.get_mut("size")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
        }
        "SandboxFileList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("files") {
                numbers("SandboxFile", field)
            }
        }
        "SandboxList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("sandboxes") {
                numbers("Sandbox", field)
            }
        }
        "SandboxPort" => {
            if let Some(field) = obj.get_mut("port")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
        }
        "SandboxPortList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("ports") {
                numbers("SandboxPort", field)
            }
        }
        "SandboxProcess" => {
            if let Some(field) = obj.get_mut("cols")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("rows")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
        }
        "SandboxProcessList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("processes") {
                numbers("SandboxProcess", field)
            }
        }
        "SandboxProcessOutput" => {
            if let Some(field) = obj.get_mut("offset")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("nextOffset")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
        }
        "ScheduleList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("schedules") {
                numbers("Schedule", field)
            }
        }
        "SessionList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("sessions") {
                numbers("Session", field)
            }
        }
        "Site" => {
            if let Some(field) = obj.get_mut("deploymentRetention")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("vars") {
                numbers("Variable", field)
            }
            if let Some(field) = obj.get_mut("timeout")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
        }
        "SiteList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("sites") {
                numbers("Site", field)
            }
        }
        "Specification" => {
            if let Some(field) = obj.get_mut("memory")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
        }
        "SpecificationList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("specifications") {
                numbers("Specification", field)
            }
        }
        "SsoDomainList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("domains") {
                numbers("SsoDomain", field)
            }
        }
        "SsoProviderList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("providers") {
                numbers("SsoProvider", field)
            }
        }
        "SsoSignInProviderList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("providers") {
                numbers("SsoSignInProvider", field)
            }
        }
        "StageList" => {
            if let Some(field) = obj.get_mut("stages") {
                numbers("Stage", field)
            }
        }
        "Subscriber" => {
            if let Some(field) = obj.get_mut("target") {
                numbers("Target", field)
            }
        }
        "SubscriberList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("subscribers") {
                numbers("Subscriber", field)
            }
        }
        "Table" => {
            if let Some(field) = obj.get_mut("indexes") {
                numbers("ColumnIndex", field)
            }
            if let Some(field) = obj.get_mut("bytesMax")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("bytesUsed")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
        }
        "TableList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("tables") {
                numbers("Table", field)
            }
        }
        "TargetList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("targets") {
                numbers("Target", field)
            }
        }
        "Team" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("prefs") {
                numbers("Preferences", field)
            }
        }
        "TeamList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("teams") {
                numbers("Team", field)
            }
        }
        "TemplateFunction" => {
            if let Some(field) = obj.get_mut("timeout")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("runtimes") {
                numbers("TemplateRuntime", field)
            }
            if let Some(field) = obj.get_mut("variables") {
                numbers("TemplateVariable", field)
            }
        }
        "TemplateFunctionList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("templates") {
                numbers("TemplateFunction", field)
            }
        }
        "TemplateSite" => {
            if let Some(field) = obj.get_mut("frameworks") {
                numbers("TemplateFramework", field)
            }
            if let Some(field) = obj.get_mut("variables") {
                numbers("TemplateVariable", field)
            }
        }
        "TemplateSiteList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("templates") {
                numbers("TemplateSite", field)
            }
        }
        "Topic" => {
            if let Some(field) = obj.get_mut("emailTotal")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("smsTotal")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("pushTotal")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
        }
        "TopicList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("topics") {
                numbers("Topic", field)
            }
        }
        "Transaction" => {
            if let Some(field) = obj.get_mut("operations")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
        }
        "TransactionList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("transactions") {
                numbers("Transaction", field)
            }
        }
        "TransferList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("transfers") {
                numbers("Transfer", field)
            }
        }
        "UsageApp" => {
            if let Some(field) = obj.get_mut("installationsTotal")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("usersTotal")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("installations") {
                numbers("Metric", field)
            }
            if let Some(field) = obj.get_mut("users") {
                numbers("Metric", field)
            }
        }
        "UsageBillingPlan" => {
            if let Some(field) = obj.get_mut("bandwidth") {
                numbers("AdditionalResource", field)
            }
            if let Some(field) = obj.get_mut("executions") {
                numbers("AdditionalResource", field)
            }
            if let Some(field) = obj.get_mut("member") {
                numbers("AdditionalResource", field)
            }
            if let Some(field) = obj.get_mut("realtime") {
                numbers("AdditionalResource", field)
            }
            if let Some(field) = obj.get_mut("realtimeMessages") {
                numbers("AdditionalResource", field)
            }
            if let Some(field) = obj.get_mut("realtimeBandwidth") {
                numbers("AdditionalResource", field)
            }
            if let Some(field) = obj.get_mut("storage") {
                numbers("AdditionalResource", field)
            }
            if let Some(field) = obj.get_mut("users") {
                numbers("AdditionalResource", field)
            }
            if let Some(field) = obj.get_mut("GBHours") {
                numbers("AdditionalResource", field)
            }
            if let Some(field) = obj.get_mut("imageTransformations") {
                numbers("AdditionalResource", field)
            }
            if let Some(field) = obj.get_mut("credits") {
                numbers("AdditionalResource", field)
            }
        }
        "UsageEventList" => {
            if let Some(field) = obj.get_mut("metrics") {
                numbers("UsageMetric", field)
            }
        }
        "UsageGaugeList" => {
            if let Some(field) = obj.get_mut("metrics") {
                numbers("UsageMetric", field)
            }
        }
        "UsageMetric" => {
            if let Some(field) = obj.get_mut("points") {
                numbers("UsageDataPoint", field)
            }
        }
        "UsageOrganization" => {
            if let Some(field) = obj.get_mut("bandwidth") {
                numbers("Metric", field)
            }
            if let Some(field) = obj.get_mut("users") {
                numbers("Metric", field)
            }
            if let Some(field) = obj.get_mut("executions") {
                numbers("Metric", field)
            }
            if let Some(field) = obj.get_mut("databasesReads") {
                numbers("Metric", field)
            }
            if let Some(field) = obj.get_mut("databasesWrites") {
                numbers("Metric", field)
            }
            if let Some(field) = obj.get_mut("reviewCreditsTotal")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("imageTransformations") {
                numbers("Metric", field)
            }
            if let Some(field) = obj.get_mut("imageTransformationsTotal")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("screenshotsGenerated") {
                numbers("Metric", field)
            }
            if let Some(field) = obj.get_mut("screenshotsGeneratedTotal")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("usersTotal")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("executionsTotal")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("executionsMBSecondsTotal")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("buildsMBSecondsTotal")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("filesStorageTotal")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("buildsStorageTotal")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("deploymentsStorageTotal")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("databasesStorageTotal")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("databasesReadsTotal")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("databasesWritesTotal")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("backupsStorageTotal")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("avatarsStorageTotal")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("videosStorageTotal")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("storageTotal")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("authPhoneTotal")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("authPhoneEstimate")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("projects") {
                numbers("UsageOrganizationProject", field)
            }
            if let Some(field) = obj.get_mut("realtimeConnections") {
                numbers("Metric", field)
            }
            if let Some(field) = obj.get_mut("realtimeConnectionsTotal")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("realtimeMessages") {
                numbers("Metric", field)
            }
            if let Some(field) = obj.get_mut("realtimeMessagesTotal")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("realtimeBandwidth") {
                numbers("Metric", field)
            }
            if let Some(field) = obj.get_mut("realtimeBandwidthTotal")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
        }
        "UsageOrganizationProject" => {
            if let Some(field) = obj.get_mut("bandwidth")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("users")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("executions")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("databasesReads")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("databasesWrites")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("executionsMBSeconds")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("buildsMBSeconds")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("storage")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("authPhoneTotal")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("databasesReadsTotal")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("databasesWritesTotal")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("reviewCredits")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("imageTransformations")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("imageTransformationsTotal")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("screenshotsGenerated")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("screenshotsGeneratedTotal")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("realtimeConnections")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("realtimeMessages")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("realtimeBandwidth")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
        }
        "UsagePresence" => {
            if let Some(field) = obj.get_mut("usersOnlineTotal")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("presences") {
                numbers("Metric", field)
            }
        }
        "UsageResources" => {
            if let Some(field) = obj.get_mut("value")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
        }
        "UsageUsers" => {
            if let Some(field) = obj.get_mut("usersTotal")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("sessionsTotal")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("users") {
                numbers("Metric", field)
            }
            if let Some(field) = obj.get_mut("sessions") {
                numbers("Metric", field)
            }
        }
        "User" => {
            if let Some(field) = obj.get_mut("prefs") {
                numbers("Preferences", field)
            }
            if let Some(field) = obj.get_mut("targets") {
                numbers("Target", field)
            }
        }
        "UserList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("users") {
                numbers("User", field)
            }
        }
        "VariableList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("variables") {
                numbers("Variable", field)
            }
        }
        "VcsContentList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("contents") {
                numbers("VcsContent", field)
            }
        }
        "VcsNamespaceList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("namespaces") {
                numbers("VcsNamespace", field)
            }
        }
        "VectorsdbCollection" => {
            if let Some(field) = obj.get_mut("indexes") {
                numbers("Index", field)
            }
            if let Some(field) = obj.get_mut("bytesMax")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("bytesUsed")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("dimension")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
        }
        "VectorsdbCollectionList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("collections") {
                numbers("VectorsdbCollection", field)
            }
        }
        "Video" => {
            if let Some(field) = obj.get_mut("size")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("duration")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("width")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("height")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("videoBitRate")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("audioBitRate")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("audioSampleRate")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("renditions") {
                numbers("VideoRendition", field)
            }
        }
        "VideoCaption" => {
            if let Some(field) = obj.get_mut("size")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
        }
        "VideoCaptionList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("captions") {
                numbers("VideoCaption", field)
            }
        }
        "VideoCodecList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("codecs") {
                numbers("VideoCodec", field)
            }
        }
        "VideoList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("videos") {
                numbers("Video", field)
            }
        }
        "VideoProfile" => {
            if let Some(field) = obj.get_mut("videoBitRate")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("audioBitRate")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("width")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("height")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
        }
        "VideoProfileList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("profiles") {
                numbers("VideoProfile", field)
            }
        }
        "VideoRendition" => {
            if let Some(field) = obj.get_mut("width")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("height")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("videoBitRate")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("audioBitRate")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("progress")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("size")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
        }
        "VideoRenditionList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("renditions") {
                numbers("VideoRendition", field)
            }
        }
        "WafRuleBypass" => {
            if let Some(field) = obj.get_mut("priority")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
        }
        "WafRuleChallenge" => {
            if let Some(field) = obj.get_mut("priority")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("difficulty")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("ttl")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
        }
        "WafRuleDeny" => {
            if let Some(field) = obj.get_mut("priority")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
        }
        "WafRuleList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
        }
        "WafRuleRateLimit" => {
            if let Some(field) = obj.get_mut("priority")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("limit")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("interval")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("maxBucketSize")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
        }
        "WafRuleRedirect" => {
            if let Some(field) = obj.get_mut("priority")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("statusCode")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
        }
        "Webhook" => {
            if let Some(field) = obj.get_mut("attempts")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
        }
        "WebhookList" => {
            if let Some(field) = obj.get_mut("total")
                && let Some(x) = field.as_f64()
            {
                *field = json!(x);
            }
            if let Some(field) = obj.get_mut("webhooks") {
                numbers("Webhook", field)
            }
        }
        _ => (),
    }
}
pub fn response_model(tool: &str) -> Option<&'static str> {
    match tool {
        "apps_create" | "apps_get" | "apps_update" | "apps_update_labels" | "apps_update_team" => {
            Some("App")
        }
        "apps_create_key" | "apps_get_key" => Some("AppKey"),
        "apps_list_keys" => Some("AppKeyList"),
        "apps_get_secret" => Some("AppSecret"),
        "apps_list_secrets" => Some("AppSecretList"),
        "apps_create_secret" => Some("AppSecretPlaintext"),
        "apps_list" => Some("AppsList"),
        "documents_db_create_failover"
        | "mongo_create"
        | "mongo_create_branch"
        | "mongo_create_failover"
        | "mongo_create_migration"
        | "mongo_create_upgrade"
        | "mongo_delete_branch"
        | "mongo_get"
        | "mongo_update"
        | "mongo_update_maintenance"
        | "mysql_create"
        | "mysql_create_branch"
        | "mysql_create_failover"
        | "mysql_create_migration"
        | "mysql_create_upgrade"
        | "mysql_delete_branch"
        | "mysql_get"
        | "mysql_update"
        | "mysql_update_maintenance"
        | "postgresql_create"
        | "postgresql_create_branch"
        | "postgresql_create_extension"
        | "postgresql_create_failover"
        | "postgresql_create_migration"
        | "postgresql_create_upgrade"
        | "postgresql_delete_branch"
        | "postgresql_delete_extension"
        | "postgresql_get"
        | "postgresql_update"
        | "postgresql_update_maintenance"
        | "tables_db_create_failover"
        | "vectors_db_create_failover" => Some("DedicatedDatabase"),
        "mongo_list_branches" | "mysql_list_branches" | "postgresql_list_branches" => {
            Some("DedicatedDatabaseBranchList")
        }
        "mongo_list" | "mysql_list" | "postgresql_list" => Some("DedicatedDatabaseList"),
        "account_create_device" | "account_get_device" => Some("Device"),
        "domains_create_purchase"
        | "domains_create_transfer_in"
        | "domains_update_purchase"
        | "domains_update_transfer_in" => Some("DomainPurchase"),
        "domains_create_transfer_out" => Some("DomainTransferOut"),
        "organization_create_ephemeral_project_key" | "project_create_ephemeral_key" => {
            Some("EphemeralKey")
        }
        "organizations_estimation_delete_organization" => Some("EstimationDeleteOrganization"),
        "account_list_identities" | "users_list_identities" => Some("IdentityList"),
        "organizations_create_invoice_payment"
        | "organizations_get_invoice"
        | "organizations_validate_invoice" => Some("Invoice"),
        "account_list_invoices" | "organizations_list_invoices" => Some("InvoiceList"),
        "account_create_jwt" | "users_create_jwt" => Some("Jwt"),
        "account_create_key"
        | "account_get_key"
        | "account_update_key"
        | "organization_create_key"
        | "organization_create_project_key"
        | "organization_get_key"
        | "organization_get_project_key"
        | "organization_update_key"
        | "organization_update_project_key"
        | "project_create_key"
        | "project_get_key"
        | "project_update_key" => Some("Key"),
        "account_list_keys"
        | "organization_list_keys"
        | "organization_list_project_keys"
        | "project_list_keys" => Some("KeyList"),
        "users_get_mfa_challenge" => Some("MfaChallengeSecret"),
        "account_create_mfa_recovery_codes"
        | "account_get_mfa_recovery_codes"
        | "account_update_mfa_recovery_codes"
        | "users_create_mfa_recovery_codes"
        | "users_get_mfa_recovery_codes"
        | "users_update_mfa_recovery_codes" => Some("MfaRecoveryCodes"),
        "account_create_mfa_authenticator" => Some("MfaType"),
        "project_update_o_auth2_amazon" => Some("OAuth2Amazon"),
        "project_update_o_auth2_apple" => Some("OAuth2Apple"),
        "project_update_o_auth2_appwrite" => Some("OAuth2Appwrite"),
        "project_update_o_auth2_atlassian" => Some("OAuth2Atlassian"),
        "project_update_o_auth2_auth0" => Some("OAuth2Auth0"),
        "project_update_o_auth2_authentik" => Some("OAuth2Authentik"),
        "project_update_o_auth2_autodesk" => Some("OAuth2Autodesk"),
        "project_update_o_auth2_bird" => Some("OAuth2Bird"),
        "project_update_o_auth2_bitbucket" => Some("OAuth2Bitbucket"),
        "project_update_o_auth2_bitly" => Some("OAuth2Bitly"),
        "project_update_o_auth2_box" => Some("OAuth2Box"),
        "project_update_o_auth2_clerk" => Some("OAuth2Clerk"),
        "project_update_o_auth2_cloudflare" => Some("OAuth2Cloudflare"),
        "project_update_o_auth2_dailymotion" => Some("OAuth2Dailymotion"),
        "project_update_o_auth2_discord" => Some("OAuth2Discord"),
        "project_update_o_auth2_disqus" => Some("OAuth2Disqus"),
        "project_update_o_auth2_dropbox" => Some("OAuth2Dropbox"),
        "project_update_o_auth2_etsy" => Some("OAuth2Etsy"),
        "project_update_o_auth2_facebook" => Some("OAuth2Facebook"),
        "project_update_o_auth2_figma" => Some("OAuth2Figma"),
        "project_update_o_auth2_fusion_auth" => Some("OAuth2FusionAuth"),
        "project_update_o_auth2_git_hub" => Some("OAuth2Github"),
        "project_update_o_auth2_gitlab" => Some("OAuth2Gitlab"),
        "project_update_o_auth2_google" => Some("OAuth2Google"),
        "project_update_o_auth2_hugging_face" => Some("OAuth2HuggingFace"),
        "project_update_o_auth2_instagram" => Some("OAuth2Instagram"),
        "project_update_o_auth2_kakao" => Some("OAuth2Kakao"),
        "project_update_o_auth2_keycloak" => Some("OAuth2Keycloak"),
        "project_update_o_auth2_kick" => Some("OAuth2Kick"),
        "project_update_o_auth2_line" => Some("OAuth2Line"),
        "project_update_o_auth2_linear" => Some("OAuth2Linear"),
        "project_update_o_auth2_linkedin" => Some("OAuth2Linkedin"),
        "project_update_o_auth2_microsoft" => Some("OAuth2Microsoft"),
        "project_update_o_auth2_naver" => Some("OAuth2Naver"),
        "project_update_o_auth2_netlify" => Some("OAuth2Netlify"),
        "project_update_o_auth2_notion" => Some("OAuth2Notion"),
        "project_update_o_auth2_oidc" => Some("OAuth2Oidc"),
        "project_update_o_auth2_okta" => Some("OAuth2Okta"),
        "project_update_o_auth2_patreon" => Some("OAuth2Patreon"),
        "project_update_o_auth2_paypal" | "project_update_o_auth2_paypal_sandbox" => {
            Some("OAuth2Paypal")
        }
        "project_update_o_auth2_podio" => Some("OAuth2Podio"),
        "project_update_o_auth2_railway" => Some("OAuth2Railway"),
        "project_update_o_auth2_reddit" => Some("OAuth2Reddit"),
        "project_update_o_auth2_resend" => Some("OAuth2Resend"),
        "project_update_o_auth2_roblox" => Some("OAuth2Roblox"),
        "project_update_o_auth2_salesforce" => Some("OAuth2Salesforce"),
        "project_update_o_auth2_slack" => Some("OAuth2Slack"),
        "project_update_o_auth2_spotify" => Some("OAuth2Spotify"),
        "project_update_o_auth2_strava" => Some("OAuth2Strava"),
        "project_update_o_auth2_stripe" => Some("OAuth2Stripe"),
        "project_update_o_auth2_supabase" => Some("OAuth2Supabase"),
        "project_update_o_auth2_tik_tok" => Some("OAuth2TikTok"),
        "project_update_o_auth2_tradeshift" | "project_update_o_auth2_tradeshift_sandbox" => {
            Some("OAuth2Tradeshift")
        }
        "project_update_o_auth2_twitch" => Some("OAuth2Twitch"),
        "project_update_o_auth2_vk" => Some("OAuth2VK"),
        "project_update_o_auth2_vercel" => Some("OAuth2Vercel"),
        "project_update_o_auth2_vipps" | "project_update_o_auth2_vipps_sandbox" => {
            Some("OAuth2Vipps")
        }
        "project_update_o_auth2_webflow" => Some("OAuth2Webflow"),
        "project_update_o_auth2_word_press" => Some("OAuth2WordPress"),
        "project_update_o_auth2_work_os" => Some("OAuth2WorkOS"),
        "project_update_o_auth2_x" => Some("OAuth2X"),
        "project_update_o_auth2_yahoo" => Some("OAuth2Yahoo"),
        "project_update_o_auth2_yandex" => Some("OAuth2Yandex"),
        "project_update_o_auth2_zoho" => Some("OAuth2Zoho"),
        "project_update_o_auth2_zoom" => Some("OAuth2Zoom"),
        "oauth2_create_device_authorization" => Some("Oauth2DeviceAuthorization"),
        "apps_create_installation_token" | "oauth2_create_token" => Some("Oauth2Token"),
        "account_create_payment_method"
        | "account_get_payment_method"
        | "account_update_payment_method"
        | "account_update_payment_method_mandate_options"
        | "account_update_payment_method_provider"
        | "organizations_get_payment_method" => Some("PaymentMethod"),
        "account_list_payment_methods" => Some("PaymentMethodList"),
        "organization_create_project"
        | "organization_get_project"
        | "organization_update_project"
        | "organization_update_project_transfer_status"
        | "project_get"
        | "project_update_account_devices_policy"
        | "project_update_auth_method"
        | "project_update_deny_aliased_email_policy"
        | "project_update_deny_corporate_email_policy"
        | "project_update_deny_disposable_email_policy"
        | "project_update_deny_free_email_policy"
        | "project_update_deny_realtime_guests_policy"
        | "project_update_labels"
        | "project_update_ldap"
        | "project_update_membership_privacy_policy"
        | "project_update_mfa_factors_policy"
        | "project_update_o_auth2_server"
        | "project_update_passkey_policy"
        | "project_update_password_dictionary_policy"
        | "project_update_password_history_policy"
        | "project_update_password_personal_data_policy"
        | "project_update_password_pwned_policy"
        | "project_update_password_rotation_policy"
        | "project_update_protocol"
        | "project_update_service"
        | "project_update_session_alert_policy"
        | "project_update_session_duration_policy"
        | "project_update_session_invalidation_policy"
        | "project_update_session_limit_policy"
        | "project_update_smtp"
        | "project_update_user_limit_policy"
        | "projects_update_team" => Some("Project"),
        "organization_list_projects" => Some("ProjectList"),
        "account_create_qr_token" | "account_get_qr_token" | "account_update_qr_token_status" => {
            Some("QrToken")
        }
        "tokens_create_file_token" | "tokens_get" | "tokens_update" => Some("ResourceToken"),
        "tokens_list" => Some("ResourceTokenList"),
        "account_create_anonymous_session"
        | "account_create_email_password_session"
        | "account_create_id_token_session"
        | "account_create_ldap_session"
        | "account_create_session"
        | "account_get_session"
        | "account_update_device_session"
        | "account_update_magic_url_session"
        | "account_update_mfa_challenge"
        | "account_update_phone_session"
        | "account_update_session"
        | "users_create_session" => Some("Session"),
        "account_list_sessions" | "users_list_sessions" => Some("SessionList"),
        "account_create_email_token"
        | "account_create_email_verification"
        | "account_create_email_verification_otp"
        | "account_create_magic_url_token"
        | "account_create_phone_token"
        | "account_create_phone_verification"
        | "account_create_recovery"
        | "account_create_recovery_otp"
        | "account_create_verification"
        | "account_update_email_verification"
        | "account_update_email_verification_otp"
        | "account_update_phone_verification"
        | "account_update_recovery"
        | "account_update_recovery_otp"
        | "account_update_verification"
        | "users_create_token" => Some("Token"),
        "account_update_passkey_token" => Some("TokenSecret"),
        "organization_create_project_transfer" | "organization_get_project_transfer" => {
            Some("Transfer")
        }
        "organization_list_project_transfers" => Some("TransferList"),
        "account_create"
        | "account_get"
        | "account_update_email"
        | "account_update_mfa"
        | "account_update_mfa_authenticator"
        | "account_update_name"
        | "account_update_password"
        | "account_update_phone"
        | "account_update_prefs"
        | "account_update_status"
        | "users_create"
        | "users_create_argon2_user"
        | "users_create_bcrypt_user"
        | "users_create_md5_user"
        | "users_create_ph_pass_user"
        | "users_create_scrypt_modified_user"
        | "users_create_scrypt_user"
        | "users_create_sha_user"
        | "users_get"
        | "users_update_email"
        | "users_update_email_verification"
        | "users_update_impersonator"
        | "users_update_labels"
        | "users_update_mfa"
        | "users_update_name"
        | "users_update_password"
        | "users_update_phone"
        | "users_update_phone_verification"
        | "users_update_status" => Some("User"),
        "users_list" => Some("UserList"),
        "webhooks_create" | "webhooks_get" | "webhooks_update" | "webhooks_update_secret" => {
            Some("Webhook")
        }
        "webhooks_list" => Some("WebhookList"),
        _ => None,
    }
}
pub fn secret_fields(model: &str) -> &'static [&'static str] {
    match model {
        "AlgoScryptModified" => &["signerKey"],
        "AppKey" => &["secret"],
        "AppSecret" => &["secret"],
        "AppSecretPlaintext" => &["secret"],
        "DedicatedDatabase" => &["connectionPassword", "connectionString"],
        "DedicatedDatabaseBranch" => &["connectionString", "password"],
        "Device" => &["secret"],
        "DomainPurchase" => &["clientSecret"],
        "DomainTransferOut" => &["authCode"],
        "EphemeralKey" => &["secret"],
        "Identity" => &[
            "providerAccessToken",
            "providerIdToken",
            "providerRefreshToken",
        ],
        "Invoice" => &["clientSecret"],
        "Jwt" => &["jwt"],
        "Key" => &["secret"],
        "MfaChallengeSecret" => &["code"],
        "MfaRecoveryCodes" => &["recoveryCodes"],
        "MfaType" => &["secret", "uri"],
        "OAuth2Amazon" => &["clientSecret"],
        "OAuth2Apple" => &["p8File"],
        "OAuth2Appwrite" => &["clientSecret"],
        "OAuth2Atlassian" => &["clientSecret"],
        "OAuth2Auth0" => &["clientSecret"],
        "OAuth2Authentik" => &["clientSecret"],
        "OAuth2Autodesk" => &["clientSecret"],
        "OAuth2Bird" => &["clientSecret"],
        "OAuth2Bitbucket" => &["secret"],
        "OAuth2Bitly" => &["clientSecret"],
        "OAuth2Box" => &["clientSecret"],
        "OAuth2Clerk" => &["clientSecret"],
        "OAuth2Cloudflare" => &["clientSecret"],
        "OAuth2Dailymotion" => &["apiSecret"],
        "OAuth2Discord" => &["clientSecret"],
        "OAuth2Disqus" => &["secretKey"],
        "OAuth2Dropbox" => &["appSecret"],
        "OAuth2Etsy" => &["sharedSecret"],
        "OAuth2Facebook" => &["appSecret"],
        "OAuth2Figma" => &["clientSecret"],
        "OAuth2FusionAuth" => &["clientSecret"],
        "OAuth2Github" => &["clientSecret"],
        "OAuth2Gitlab" => &["secret"],
        "OAuth2Google" => &["clientSecret"],
        "OAuth2HuggingFace" => &["clientSecret"],
        "OAuth2Instagram" => &["clientSecret"],
        "OAuth2Kakao" => &["clientSecret"],
        "OAuth2Keycloak" => &["clientSecret"],
        "OAuth2Kick" => &["clientSecret"],
        "OAuth2Line" => &["clientSecret"],
        "OAuth2Linear" => &["clientSecret"],
        "OAuth2Linkedin" => &["primaryClientSecret"],
        "OAuth2Microsoft" => &["applicationSecret"],
        "OAuth2Naver" => &["clientSecret"],
        "OAuth2Netlify" => &["clientSecret"],
        "OAuth2Notion" => &["oauthClientSecret"],
        "OAuth2Oidc" => &["clientSecret"],
        "OAuth2Okta" => &["clientSecret"],
        "OAuth2Patreon" => &["clientSecret"],
        "OAuth2Paypal" => &["secretKey"],
        "OAuth2Podio" => &["clientSecret"],
        "OAuth2Railway" => &["clientSecret"],
        "OAuth2Reddit" => &["clientSecret"],
        "OAuth2Resend" => &["clientSecret"],
        "OAuth2Roblox" => &["clientSecret"],
        "OAuth2Salesforce" => &["customerSecret"],
        "OAuth2Slack" => &["clientSecret"],
        "OAuth2Spotify" => &["clientSecret"],
        "OAuth2Strava" => &["clientSecret"],
        "OAuth2Stripe" => &["apiSecretKey"],
        "OAuth2Supabase" => &["clientSecret"],
        "OAuth2TikTok" => &["clientSecret"],
        "OAuth2Tradeshift" => &["oauth2ClientSecret"],
        "OAuth2Twitch" => &["clientSecret"],
        "OAuth2VK" => &["clientSecret"],
        "OAuth2Vercel" => &["clientSecret"],
        "OAuth2Vipps" => &["clientSecret"],
        "OAuth2Webflow" => &["clientSecret"],
        "OAuth2WordPress" => &["clientSecret"],
        "OAuth2WorkOS" => &["clientSecret"],
        "OAuth2X" => &["secretKey"],
        "OAuth2Yahoo" => &["clientSecret"],
        "OAuth2Yandex" => &["clientSecret"],
        "OAuth2Zoho" => &["clientSecret"],
        "OAuth2Zoom" => &["clientSecret"],
        "Oauth2DeviceAuthorization" => &["device_code"],
        "Oauth2Token" => &["access_token", "id_token", "refresh_token"],
        "PaymentAuthentication" => &["clientSecret"],
        "PaymentMethod" => &["clientSecret"],
        "Project" => &["ldapBindPassword", "smtpPassword"],
        "QrToken" => &["secret"],
        "ResourceToken" => &["secret"],
        "Session" => &["providerAccessToken", "providerRefreshToken", "secret"],
        "Token" => &["secret"],
        "TokenSecret" => &["secret"],
        "Transfer" => &["secret"],
        "User" => &["password"],
        "Webhook" => &["authPassword", "secret"],
        _ => &[],
    }
}
pub fn child_model(model: &str, key: &str) -> Option<&'static str> {
    match (model, key) {
        ("App", "secrets") => Some("AppSecret"),
        ("AppKeyList", "keys") => Some("AppKey"),
        ("AppSecretList", "secrets") => Some("AppSecret"),
        ("AppsList", "apps") => Some("App"),
        ("DedicatedDatabaseBranchList", "branches") => Some("DedicatedDatabaseBranch"),
        ("DedicatedDatabaseList", "databases") => Some("DedicatedDatabase"),
        ("Device", "sessions") => Some("Session"),
        ("EstimationDeleteOrganization", "unpaidInvoices") => Some("Invoice"),
        ("IdentityList", "identities") => Some("Identity"),
        ("InvoiceList", "invoices") => Some("Invoice"),
        ("KeyList", "keys") => Some("Key"),
        ("PaymentMethodList", "paymentMethods") => Some("PaymentMethod"),
        ("ProjectList", "projects") => Some("Project"),
        ("ResourceTokenList", "tokens") => Some("ResourceToken"),
        ("SessionList", "sessions") => Some("Session"),
        ("TransferList", "transfers") => Some("Transfer"),
        ("UserList", "users") => Some("User"),
        ("WebhookList", "webhooks") => Some("Webhook"),
        _ => None,
    }
}
