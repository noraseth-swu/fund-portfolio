use crate::api::AppState;
use crate::api::auth::AuthUser;
use crate::db::DbPool;
use axum::{
    Json,
    extract::{Path, Query, State},
    http::StatusCode,
    response::IntoResponse,
};
use serde::{Deserialize, Serialize};
use sqlx::Row;
use std::sync::Arc;
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PayrollLineItem {
    pub label: String,
    /// "INCOME" | "TAX" | "PVD" | "SSO" | "DEDUCTION"
    pub category: String,
    pub amount: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PayrollRecord {
    pub id: String,
    pub user_id: String,
    pub tax_year: i32,
    pub pay_month: String,
    pub employer_name: Option<String>,
    pub gross_salary: f64,
    pub bonus: f64,
    pub other_income: f64,
    pub tax_withheld: f64,
    pub social_security: f64,
    pub pvd_employee: f64,
    pub pvd_employer: f64,
    pub other_deductions: f64,
    pub net_pay: f64,
    pub line_items_json: Option<String>,
    pub source_type: String,
    pub note: Option<String>,
    pub updated_at: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct YearQuery {
    pub year: Option<i32>,
    pub project: Option<bool>,
    pub expected_bonus: Option<f64>,
}

#[derive(Debug, Deserialize)]
pub struct ParsePayrollRequest {
    pub text: Option<String>,
    pub pdf_base64: Option<String>,
    pub image_base64: Option<String>,
    pub mime_type: Option<String>,
}

fn de_null_f64<'de, D>(deserializer: D) -> Result<f64, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let opt = Option::<f64>::deserialize(deserializer)?;
    Ok(opt.unwrap_or(0.0))
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ParsedPayrollDraft {
    pub pay_month: String,
    pub employer_name: Option<String>,
    #[serde(default, deserialize_with = "de_null_f64")]
    pub gross_salary: f64,
    #[serde(default, deserialize_with = "de_null_f64")]
    pub bonus: f64,
    #[serde(default, deserialize_with = "de_null_f64")]
    pub other_income: f64,
    #[serde(default, deserialize_with = "de_null_f64")]
    pub tax_withheld: f64,
    #[serde(default, deserialize_with = "de_null_f64")]
    pub social_security: f64,
    #[serde(default, deserialize_with = "de_null_f64")]
    pub pvd_employee: f64,
    #[serde(default, deserialize_with = "de_null_f64")]
    pub pvd_employer: f64,
    #[serde(default, deserialize_with = "de_null_f64")]
    pub other_deductions: f64,
    #[serde(default, deserialize_with = "de_null_f64")]
    pub net_pay: f64,
    #[serde(default)]
    pub line_items: Vec<PayrollLineItem>,
}

#[derive(Debug, Deserialize)]
pub struct UpsertPayrollRecordRequest {
    pub pay_month: String,
    pub employer_name: Option<String>,
    pub gross_salary: f64,
    pub bonus: f64,
    pub other_income: f64,
    pub tax_withheld: f64,
    pub social_security: f64,
    pub pvd_employee: f64,
    pub pvd_employer: f64,
    pub other_deductions: f64,
    pub net_pay: f64,
    pub line_items: Option<Vec<PayrollLineItem>>,
    pub source_type: Option<String>,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TaxProfile {
    pub user_id: String,
    pub tax_year: i32,
    pub income_40_2: f64,
    pub tax_withheld_40_2: f64,
    pub personal_allowance: f64,
    pub spouse_allowance: f64,
    pub child_allowance: f64,
    pub parent_allowance: f64,
    pub disabled_allowance: f64,
    pub parent_health_insurance: f64,
    pub life_insurance: f64,
    pub health_insurance: f64,
    pub pension_insurance: f64,
    pub home_loan_interest: f64,
    pub political_party_donation: f64,
    pub easy_e_receipt: f64,
    pub domestic_travel_allowance: f64,
    pub donation_general: f64,
    pub donation_education_2x: f64,
    pub other_deduction: f64,
    pub nsf_contribution: f64,
    pub pregnancy_childbirth: f64,
    pub social_enterprise: f64,
    pub thai_esgx: f64,
    pub home_construction: f64,
    pub art_purchase: f64,
    pub annualize_projection: bool,
}

impl TaxProfile {
    pub fn default_for(user_id: &str, tax_year: i32) -> Self {
        Self {
            user_id: user_id.to_string(),
            tax_year,
            income_40_2: 0.0,
            tax_withheld_40_2: 0.0,
            personal_allowance: 60_000.0,
            spouse_allowance: 0.0,
            child_allowance: 0.0,
            parent_allowance: 0.0,
            disabled_allowance: 0.0,
            parent_health_insurance: 0.0,
            life_insurance: 0.0,
            health_insurance: 0.0,
            pension_insurance: 0.0,
            home_loan_interest: 0.0,
            political_party_donation: 0.0,
            easy_e_receipt: 0.0,
            domestic_travel_allowance: 0.0,
            donation_general: 0.0,
            donation_education_2x: 0.0,
            other_deduction: 0.0,
            nsf_contribution: 0.0,
            pregnancy_childbirth: 0.0,
            social_enterprise: 0.0,
            thai_esgx: 0.0,
            home_construction: 0.0,
            art_purchase: 0.0,
            annualize_projection: false,
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct UpdateTaxProfileRequest {
    pub income_40_2: f64,
    pub tax_withheld_40_2: f64,
    pub personal_allowance: f64,
    pub spouse_allowance: f64,
    pub child_allowance: f64,
    pub parent_allowance: f64,
    pub disabled_allowance: f64,
    pub parent_health_insurance: f64,
    pub life_insurance: f64,
    pub health_insurance: f64,
    pub pension_insurance: f64,
    pub home_loan_interest: f64,
    pub political_party_donation: f64,
    pub easy_e_receipt: f64,
    pub domestic_travel_allowance: f64,
    pub donation_general: f64,
    pub donation_education_2x: f64,
    pub other_deduction: f64,
    #[serde(default)]
    pub nsf_contribution: f64,
    #[serde(default)]
    pub pregnancy_childbirth: f64,
    #[serde(default)]
    pub social_enterprise: f64,
    #[serde(default)]
    pub thai_esgx: f64,
    #[serde(default)]
    pub home_construction: f64,
    #[serde(default)]
    pub art_purchase: f64,
    pub annualize_projection: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PortfolioTaxPurchases {
    pub rmf_amount: f64,
    pub thai_esg_amount: f64,
    pub ssf_amount: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct TaxBracketStep {
    pub min_income: f64,
    pub max_income: Option<f64>,
    pub rate_percent: f64,
    pub taxable_in_bracket: f64,
    pub tax_in_bracket: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct TaxCalculationResult {
    pub income_40_1_gross: f64,
    pub pvd_exempt_over_10k: f64,
    pub income_40_2: f64,
    pub assessable_income_after_pvd: f64,
    pub standard_expense_deduction: f64,
    pub income_after_expense: f64,
    pub pvd_allowance_up_to_10k: f64,
    pub sso_used: f64,
    pub personal_and_other_allowances: f64,
    pub portfolio_tax_fund_deduction: f64,
    pub total_allowances: f64,
    pub income_before_donation: f64,
    pub donation_edu_2x_used: f64,
    pub donation_general_used: f64,
    pub donation_deduction: f64,
    pub net_taxable_income: f64,
    pub marginal_rate_percent: f64,
    pub calculated_tax: f64,
    pub min_tax_40_2: f64,
    pub tax_payable: f64,
    pub total_tax_withheld: f64,
    /// บวก = จ่ายเพิ่ม, ลบ = ชำระไว้เกิน / ขอคืนภาษี
    pub net_tax_due_or_refund: f64,
    pub brackets: Vec<TaxBracketStep>,
}

#[derive(Debug, Clone, Serialize)]
pub struct TaxQuotaSummary {
    pub rmf_max_quota: f64,
    pub rmf_used: f64,
    pub rmf_remaining: f64,
    pub thai_esg_max_quota: f64,
    pub thai_esg_used: f64,
    pub thai_esg_remaining: f64,
    pub retirement_bucket_cap: f64,
    pub retirement_bucket_used: f64,
    pub retirement_bucket_remaining: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct TaxYearRules {
    pub tax_year: i32,
    pub sso_max: f64,
    pub ssf_enabled: bool,
    pub ssf_max: f64,
    pub thai_esg_max: f64,
    pub thai_esgx_enabled: bool,
    pub easy_e_receipt_enabled: bool,
    pub easy_e_receipt_max: f64,
    pub domestic_travel_enabled: bool,
    pub domestic_travel_max: f64,
    pub home_construction_enabled: bool,
    pub home_construction_max: f64,
    pub art_purchase_enabled: bool,
    pub art_purchase_max: f64,
}

impl TaxYearRules {
    /// กฎและเพดานลดหย่อนภาษีแยกตามปีภาษี (Immutable สำหรับปีที่ผ่านมาแล้ว)
    pub fn for_year(tax_year: i32) -> Self {
        match tax_year {
            ..=2024 => Self {
                tax_year,
                sso_max: 9_000.0,
                ssf_enabled: true,
                ssf_max: 200_000.0,
                thai_esg_max: 300_000.0,
                thai_esgx_enabled: false,
                easy_e_receipt_enabled: true,
                easy_e_receipt_max: 50_000.0,
                domestic_travel_enabled: false,
                domestic_travel_max: 0.0,
                home_construction_enabled: true,
                home_construction_max: 100_000.0,
                art_purchase_enabled: false,
                art_purchase_max: 0.0,
            },
            2025 => Self {
                tax_year,
                sso_max: 9_000.0,
                ssf_enabled: false,
                ssf_max: 0.0,
                thai_esg_max: 300_000.0,
                thai_esgx_enabled: true,
                easy_e_receipt_enabled: true,
                easy_e_receipt_max: 50_000.0,
                domestic_travel_enabled: true,
                domestic_travel_max: 20_000.0,
                home_construction_enabled: true,
                home_construction_max: 100_000.0,
                art_purchase_enabled: true,
                art_purchase_max: 100_000.0,
            },
            _ => Self {
                tax_year,
                sso_max: 10_500.0,
                ssf_enabled: false,
                ssf_max: 0.0,
                thai_esg_max: 300_000.0,
                thai_esgx_enabled: false,
                easy_e_receipt_enabled: false,
                easy_e_receipt_max: 0.0,
                domestic_travel_enabled: false,
                domestic_travel_max: 0.0,
                home_construction_enabled: false,
                home_construction_max: 0.0,
                art_purchase_enabled: true,
                art_purchase_max: 100_000.0,
            },
        }
    }
}

#[derive(Debug, Serialize)]
pub struct TaxSummaryResponse {
    pub tax_year: i32,
    pub months_recorded: usize,
    pub is_projected: bool,
    pub projected_months_added: usize,
    pub expected_bonus: f64,
    pub rules: TaxYearRules,
    pub payroll_totals: PayrollYtdTotals,
    pub profile: TaxProfile,
    pub portfolio_purchases: PortfolioTaxPurchases,
    pub income_tax_baseline: TaxCalculationResult,
    pub with_portfolio: TaxCalculationResult,
    pub quotas: TaxQuotaSummary,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct PayrollYtdTotals {
    pub gross_salary: f64,
    pub bonus: f64,
    pub other_income: f64,
    pub total_income_40_1: f64,
    pub tax_withheld: f64,
    pub social_security: f64,
    pub pvd_employee: f64,
    pub pvd_employer: f64,
    pub other_deductions: f64,
    pub net_pay: f64,
}

fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

fn parse_tax_year_from_pay_month(pay_month: &str) -> Option<i32> {
    let parts: Vec<&str> = pay_month.trim().split('-').collect();
    if parts.len() != 2 || parts[0].len() != 4 || parts[1].len() != 2 {
        return None;
    }
    let year: i32 = parts[0].parse().ok()?;
    let month: u32 = parts[1].parse().ok()?;
    if !(1..=12).contains(&month) || !(2000..=2100).contains(&year) {
        return None;
    }
    Some(year)
}

pub fn compute_progressive_brackets(net_income: f64) -> (f64, f64, Vec<TaxBracketStep>) {
    let brackets_def: [(f64, Option<f64>, f64); 8] = [
        (0.0, Some(150_000.0), 0.0),
        (150_000.0, Some(300_000.0), 5.0),
        (300_000.0, Some(500_000.0), 10.0),
        (500_000.0, Some(750_000.0), 15.0),
        (750_000.0, Some(1_000_000.0), 20.0),
        (1_000_000.0, Some(2_000_000.0), 25.0),
        (2_000_000.0, Some(5_000_000.0), 30.0),
        (5_000_000.0, None, 35.0),
    ];

    let mut total_tax = 0.0;
    let mut marginal_rate = 0.0;
    let mut steps = Vec::with_capacity(8);

    for (min_inc, max_inc, rate) in brackets_def {
        let taxable_in_bracket = if net_income <= min_inc {
            0.0
        } else if let Some(max_v) = max_inc {
            (net_income.min(max_v) - min_inc).max(0.0)
        } else {
            (net_income - min_inc).max(0.0)
        };
        let tax_in_bracket = round2(taxable_in_bracket * (rate / 100.0));
        if taxable_in_bracket > 0.0 {
            marginal_rate = rate;
        }
        total_tax += tax_in_bracket;
        steps.push(TaxBracketStep {
            min_income: min_inc,
            max_income: max_inc,
            rate_percent: rate,
            taxable_in_bracket: round2(taxable_in_bracket),
            tax_in_bracket,
        });
    }

    (round2(total_tax), marginal_rate, steps)
}

/// คำนวณภาษีเงินได้บุคคลธรรมดาตามโครงสร้าง ภ.ง.ด.90/91 ของกรมสรรพากร
pub fn calculate_thai_pit(
    totals: &PayrollYtdTotals,
    profile: &TaxProfile,
    portfolio: &PortfolioTaxPurchases,
) -> (TaxCalculationResult, TaxQuotaSummary) {
    let income_40_1_gross = round2(totals.total_income_40_1);
    let total_assessable_base = round2(income_40_1_gross + profile.income_40_2.max(0.0));

    // กฎ ภ.ง.ด.90: เงินสะสม PVD ส่วนที่เกิน 10,000 บาท หักจากเงินได้ 40(1) ก่อน (สูงสุดตามเพดาน 15% ของค่าจ้างหรือ 500k)
    // ส่วนที่ไม่เกิน 10,000 บาท นำไปใส่ในใบแนบค่าลดหย่อน ข้อ 8
    let pvd_total = totals.pvd_employee.max(0.0).min(500_000.0);
    let pvd_under_10k = pvd_total.min(10_000.0);
    let pvd_over_10k = (pvd_total - 10_000.0).max(0.0).min(income_40_1_gross);

    let net_40_1 = (income_40_1_gross - pvd_over_10k).max(0.0);
    let assessable_after_pvd = round2(net_40_1 + profile.income_40_2.max(0.0));

    // หักค่าใช้จ่ายเหมา 50% แต่ไม่เกิน 100,000 บาท
    let standard_expense = round2((assessable_after_pvd * 0.5).min(100_000.0));
    let income_after_expense = round2((assessable_after_pvd - standard_expense).max(0.0));

    // ค่าลดหย่อนส่วนตัวและครอบครัว
    let personal = profile.personal_allowance.max(0.0).min(60_000.0);
    let spouse = profile.spouse_allowance.max(0.0).min(60_000.0);
    let child = profile.child_allowance.max(0.0);
    let parent = profile.parent_allowance.max(0.0).min(120_000.0);
    let disabled = profile.disabled_allowance.max(0.0);
    let parent_health = profile.parent_health_insurance.max(0.0).min(15_000.0);

    // เบี้ยประกันชีวิต + ประกันสุขภาพตนเอง รวมกันไม่เกิน 100,000 บาท (สุขภาพสูงสุด 25,000 บาท)
    let health_capped = profile.health_insurance.max(0.0).min(25_000.0);
    let life_plus_health = (profile.life_insurance.max(0.0) + health_capped).min(100_000.0);

    let rules = TaxYearRules::for_year(profile.tax_year);

    // ประกันสังคม (อ้างอิงเพดานจาก TaxYearRules)
    let sso = totals.social_security.max(0.0).min(rules.sso_max);

    let home_interest = profile.home_loan_interest.max(0.0).min(100_000.0);
    let political_party = profile.political_party_donation.max(0.0).min(10_000.0);
    let easy_e_receipt = if rules.easy_e_receipt_enabled {
        profile
            .easy_e_receipt
            .max(0.0)
            .min(rules.easy_e_receipt_max)
    } else {
        0.0
    };
    let domestic_travel = if rules.domestic_travel_enabled {
        profile
            .domestic_travel_allowance
            .max(0.0)
            .min(rules.domestic_travel_max)
    } else {
        0.0
    };

    // กองทุนรวมเพื่อการเลี้ยงชีพ (RMF) + SSF + บำนาญ + PVD <= 500,000 บาท
    let thirty_pct_income = round2(total_assessable_base * 0.30);
    let retirement_cap = 500_000.0;
    let remaining_after_pvd = (retirement_cap - pvd_total).max(0.0);

    let rmf_max_quota = round2(thirty_pct_income.min(remaining_after_pvd));
    let rmf_used = round2(portfolio.rmf_amount.max(0.0).min(rmf_max_quota));

    let ssf_cap = if rules.ssf_enabled {
        round2(thirty_pct_income.min(rules.ssf_max))
    } else {
        0.0
    };
    let ssf_used = round2(
        portfolio
            .ssf_amount
            .max(0.0)
            .min(ssf_cap)
            .min((remaining_after_pvd - rmf_used).max(0.0)),
    );

    let pension_max = round2(
        (total_assessable_base * 0.15)
            .min(200_000.0)
            .min((remaining_after_pvd - rmf_used - ssf_used).max(0.0)),
    );
    let pension_used = round2(profile.pension_insurance.max(0.0).min(pension_max));
    let nsf_used = round2(
        profile
            .nsf_contribution
            .max(0.0)
            .min(30_000.0)
            .min((remaining_after_pvd - rmf_used - ssf_used - pension_used).max(0.0)),
    );

    // ThaiESG / ThaiESGX แยกวงเงินต่างหาก: สูงสุด 30% ของเงินได้พึงประเมิน และไม่เกิน 300,000 บาท
    let thai_esg_max_quota = round2(thirty_pct_income.min(rules.thai_esg_max));
    let thai_esgx_input = if rules.thai_esgx_enabled {
        profile.thai_esgx.max(0.0)
    } else {
        0.0
    };
    let thai_esg_used =
        round2((portfolio.thai_esg_amount.max(0.0) + thai_esgx_input).min(thai_esg_max_quota));

    let pregnancy = profile.pregnancy_childbirth.max(0.0).min(60_000.0);
    let social_ent = profile.social_enterprise.max(0.0).min(100_000.0);
    let home_build = if rules.home_construction_enabled {
        profile
            .home_construction
            .max(0.0)
            .min(rules.home_construction_max)
    } else {
        0.0
    };
    let art_buy = if rules.art_purchase_enabled {
        profile.art_purchase.max(0.0).min(rules.art_purchase_max)
    } else {
        0.0
    };

    let personal_and_other = round2(
        personal
            + spouse
            + child
            + parent
            + disabled
            + parent_health
            + life_plus_health
            + sso
            + nsf_used
            + home_interest
            + pregnancy
            + political_party
            + social_ent
            + easy_e_receipt
            + home_build
            + art_buy
            + domestic_travel
            + pension_used
            + profile.other_deduction.max(0.0),
    );

    let portfolio_fund_deduction = round2(rmf_used + ssf_used + thai_esg_used);
    let total_allowances = round2(pvd_under_10k + personal_and_other + portfolio_fund_deduction);

    let before_donation = (income_after_expense - total_allowances).max(0.0);
    // บริจาค 2 เท่า + บริจาคทั่วไป (ไม่เกินอย่างละ 10% ของเงินได้หลังหักค่าใช้จ่ายและค่าลดหย่อน)
    let edu_2x = round2((profile.donation_education_2x.max(0.0) * 2.0).min(before_donation * 0.10));
    let after_edu = (before_donation - edu_2x).max(0.0);
    let gen_don = round2(profile.donation_general.max(0.0).min(after_edu * 0.10));
    let donation_deduction = round2(edu_2x + gen_don);

    let net_taxable_income = round2((after_edu - gen_don).max(0.0));
    let (calculated_tax, marginal_rate, brackets) =
        compute_progressive_brackets(net_taxable_income);

    // ภาษีขั้นต่ำ 0.5% สำหรับเงินได้ที่ไม่ใช่ 40(1) กรณี >= 120,000 บาท และคำนวณเกิน 5,000 บาท
    let min_tax_40_2 = if profile.income_40_2 >= 120_000.0 {
        let m = round2(profile.income_40_2 * 0.005);
        if m > 5_000.0 { m } else { 0.0 }
    } else {
        0.0
    };

    let tax_payable = round2(calculated_tax.max(min_tax_40_2));
    let total_tax_withheld =
        round2(totals.tax_withheld.max(0.0) + profile.tax_withheld_40_2.max(0.0));
    let net_tax_due_or_refund = round2(tax_payable - total_tax_withheld);

    let retirement_used = round2(pvd_total + rmf_used + ssf_used + pension_used + nsf_used);
    let quotas = TaxQuotaSummary {
        rmf_max_quota,
        rmf_used,
        rmf_remaining: round2((rmf_max_quota - rmf_used).max(0.0)),
        thai_esg_max_quota,
        thai_esg_used,
        thai_esg_remaining: round2((thai_esg_max_quota - thai_esg_used).max(0.0)),
        retirement_bucket_cap: retirement_cap,
        retirement_bucket_used: retirement_used,
        retirement_bucket_remaining: round2((retirement_cap - retirement_used).max(0.0)),
    };

    let result = TaxCalculationResult {
        income_40_1_gross,
        pvd_exempt_over_10k: round2(pvd_over_10k),
        income_40_2: round2(profile.income_40_2.max(0.0)),
        assessable_income_after_pvd: assessable_after_pvd,
        standard_expense_deduction: standard_expense,
        income_after_expense,
        pvd_allowance_up_to_10k: round2(pvd_under_10k),
        sso_used: round2(sso),
        personal_and_other_allowances: personal_and_other,
        portfolio_tax_fund_deduction: portfolio_fund_deduction,
        total_allowances,
        income_before_donation: round2(before_donation),
        donation_edu_2x_used: edu_2x,
        donation_general_used: gen_don,
        donation_deduction,
        net_taxable_income,
        marginal_rate_percent: marginal_rate,
        calculated_tax,
        min_tax_40_2,
        tax_payable,
        total_tax_withheld,
        net_tax_due_or_refund,
        brackets,
    };

    (result, quotas)
}

async fn load_payroll_records_for_year(
    pool: &DbPool,
    user_id: &str,
    tax_year: i32,
) -> Result<Vec<PayrollRecord>, sqlx::Error> {
    let rows = sqlx::query(
        r#"
        SELECT id, user_id, tax_year, pay_month, employer_name, gross_salary, bonus,
               other_income, tax_withheld, social_security, pvd_employee, pvd_employer,
               other_deductions, net_pay, line_items_json, source_type, note, updated_at
        FROM payroll_records
        WHERE user_id = ?1 AND tax_year = ?2
        ORDER BY pay_month ASC
        "#,
    )
    .bind(user_id)
    .bind(tax_year)
    .fetch_all(pool)
    .await?;

    Ok(rows
        .into_iter()
        .map(|r| PayrollRecord {
            id: r.get("id"),
            user_id: r.get("user_id"),
            tax_year: r.get("tax_year"),
            pay_month: r.get("pay_month"),
            employer_name: r.get("employer_name"),
            gross_salary: r.get("gross_salary"),
            bonus: r.get("bonus"),
            other_income: r.get("other_income"),
            tax_withheld: r.get("tax_withheld"),
            social_security: r.get("social_security"),
            pvd_employee: r.get("pvd_employee"),
            pvd_employer: r.get("pvd_employer"),
            other_deductions: r.get("other_deductions"),
            net_pay: r.get("net_pay"),
            line_items_json: r.get("line_items_json"),
            source_type: r.get("source_type"),
            note: r.get("note"),
            updated_at: r.get("updated_at"),
        })
        .collect())
}

async fn load_or_default_tax_profile(
    pool: &DbPool,
    user_id: &str,
    tax_year: i32,
) -> Result<TaxProfile, sqlx::Error> {
    let row = sqlx::query(
        r#"
        SELECT user_id, tax_year, income_40_2, tax_withheld_40_2, personal_allowance,
               spouse_allowance, child_allowance, parent_allowance, disabled_allowance,
               parent_health_insurance, life_insurance, health_insurance, pension_insurance,
               home_loan_interest, political_party_donation, easy_e_receipt,
               domestic_travel_allowance, donation_general, donation_education_2x,
               other_deduction, nsf_contribution, pregnancy_childbirth, social_enterprise,
               thai_esgx, home_construction, art_purchase, annualize_projection
        FROM tax_profiles
        WHERE user_id = ?1 AND tax_year = ?2
        LIMIT 1
        "#,
    )
    .bind(user_id)
    .bind(tax_year)
    .fetch_optional(pool)
    .await?;

    Ok(match row {
        Some(r) => {
            let ann: i64 = r.get("annualize_projection");
            TaxProfile {
                user_id: r.get("user_id"),
                tax_year: r.get("tax_year"),
                income_40_2: r.get("income_40_2"),
                tax_withheld_40_2: r.get("tax_withheld_40_2"),
                personal_allowance: r.get("personal_allowance"),
                spouse_allowance: r.get("spouse_allowance"),
                child_allowance: r.get("child_allowance"),
                parent_allowance: r.get("parent_allowance"),
                disabled_allowance: r.get("disabled_allowance"),
                parent_health_insurance: r.get("parent_health_insurance"),
                life_insurance: r.get("life_insurance"),
                health_insurance: r.get("health_insurance"),
                pension_insurance: r.get("pension_insurance"),
                home_loan_interest: r.get("home_loan_interest"),
                political_party_donation: r.get("political_party_donation"),
                easy_e_receipt: r.get("easy_e_receipt"),
                domestic_travel_allowance: r.get("domestic_travel_allowance"),
                donation_general: r.get("donation_general"),
                donation_education_2x: r.get("donation_education_2x"),
                other_deduction: r.get("other_deduction"),
                nsf_contribution: r.get("nsf_contribution"),
                pregnancy_childbirth: r.get("pregnancy_childbirth"),
                social_enterprise: r.get("social_enterprise"),
                thai_esgx: r.get("thai_esgx"),
                home_construction: r.get("home_construction"),
                art_purchase: r.get("art_purchase"),
                annualize_projection: ann != 0,
            }
        }
        None => TaxProfile::default_for(user_id, tax_year),
    })
}

async fn load_portfolio_tax_purchases(
    pool: &DbPool,
    user_id: &str,
    tax_year: i32,
) -> PortfolioTaxPurchases {
    let start_date = format!("{:04}-01-01", tax_year);
    let end_date = format!("{:04}-12-31", tax_year);

    let rows = sqlx::query(
        r#"
        SELECT t.proj_id, t.fund_abbr, t.total_amount,
               COALESCE(
                   (SELECT m.tax_type FROM fund_metadata m
                    WHERE m.proj_id = t.proj_id
                      AND (m.fund_class_name = COALESCE(t.fund_abbr, '') OR m.fund_class_name = 'main')
                    LIMIT 1),
                   ''
               ) AS meta_tax_type
        FROM transactions t
        WHERE t.user_id = ?1
          AND UPPER(t.trans_type) = 'BUY'
          AND t.trans_date >= ?2
          AND t.trans_date <= ?3
        "#,
    )
    .bind(user_id)
    .bind(&start_date)
    .bind(&end_date)
    .fetch_all(pool)
    .await
    .unwrap_or_default();

    let mut out = PortfolioTaxPurchases {
        rmf_amount: 0.0,
        thai_esg_amount: 0.0,
        ssf_amount: 0.0,
    };

    for row in rows {
        let proj_id: String = row.get("proj_id");
        let fund_abbr: Option<String> = row.get("fund_abbr");
        let total_amount_str: String = row.get("total_amount");
        let meta_tax_type: String = row.get("meta_tax_type");
        let amt: f64 = total_amount_str.parse().unwrap_or(0.0);
        if amt <= 0.0 {
            continue;
        }

        let combined = format!(
            "{} {} {}",
            meta_tax_type.to_uppercase(),
            fund_abbr.unwrap_or_default().to_uppercase(),
            proj_id.to_uppercase()
        );

        if combined.contains("THAIESG") || combined.contains("THAI ESG") {
            out.thai_esg_amount += amt;
        } else if combined.contains("RMF") {
            out.rmf_amount += amt;
        } else if combined.contains("SSF") {
            out.ssf_amount += amt;
        }
    }

    out.rmf_amount = round2(out.rmf_amount);
    out.thai_esg_amount = round2(out.thai_esg_amount);
    out.ssf_amount = round2(out.ssf_amount);
    out
}

/// POST /api/payroll/parse
/// วิเคราะห์สลิปเงินเดือน (PDF หรือรูปภาพ PNG/JPG หรือข้อความ) แบบ General ด้วย Gemini โดยไม่บันทึกไฟล์ลงดิสก์
pub async fn parse_payroll_slip(
    State(state): State<Arc<AppState>>,
    _auth: AuthUser,
    Json(payload): Json<ParsePayrollRequest>,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    if state.gemini_api_key.is_empty() {
        return Err((
            StatusCode::BAD_REQUEST,
            "GEMINI_API_KEY is not configured on the server.".to_string(),
        ));
    }

    let system_instructions = r#"You are a precision general payroll slip parser supporting Thai and English payslips from ANY employer/company.
Extract monthly salary and deduction fields into a strict JSON object.
RULES:
1. pay_month: 'YYYY-MM' in Common Era (CE). Convert Buddhist Era years (e.g. 2569 -> 2026, 2568 -> 2025). If Pay Date is 27/11/2569, pay_month is '2026-11'.
2. employer_name: Company/Employer name or null.
3. gross_salary: Monthly base salary (เงินเดือน / Base Salary) for THIS month (NOT YTD cumulative).
4. bonus: Bonus paid in THIS month (โบนัส / Bonus), else 0.
5. other_income: Sum of all other taxable monthly income items for THIS month (OT, allowance, BYOD, commission, shift, etc.), else 0.
6. tax_withheld: Monthly income tax withheld (ภาษีหัก ณ ที่จ่าย / Withholding Tax) for THIS month (NOT YTD 'Collect taxes'), else 0.
7. social_security: Monthly employee Social Security contribution (ประกันสังคม / SSO) for THIS month (NOT YTD 'TT-SSF'), else 0.
8. pvd_employee: Monthly employee Provident Fund contribution (กองทุนสำรองเลี้ยงชีพ-พนักงาน / PVD Employee) for THIS month (NOT YTD), else 0.
9. pvd_employer: Monthly employer PVD contribution if shown, else 0.
10. other_deductions: Monthly non-tax-deductible post-tax deductions (e.g. housing loan / GHB / ธอส., coop, student loan), else 0.
11. net_pay: Net payment (Total Payment / Net Pay) for THIS month.
12. line_items: Array of { "label": string, "category": "INCOME"|"TAX"|"PVD"|"SSO"|"DEDUCTION", "amount": number } for monthly line items.

Return ONLY valid JSON matching:
{
  "pay_month": "YYYY-MM",
  "employer_name": string | null,
  "gross_salary": number,
  "bonus": number,
  "other_income": number,
  "tax_withheld": number,
  "social_security": number,
  "pvd_employee": number,
  "pvd_employer": number,
  "other_deductions": number,
  "net_pay": number,
  "line_items": [{ "label": string, "category": string, "amount": number }]
}"#;

    let mut parts = Vec::new();
    if let Some(ref pdf_b64) = payload.pdf_base64
        && !pdf_b64.trim().is_empty()
    {
        parts.push(serde_json::json!({
            "inlineData": {
                "mimeType": "application/pdf",
                "data": pdf_b64.trim()
            }
        }));
    }
    if let Some(ref img_b64) = payload.image_base64
        && !img_b64.trim().is_empty()
    {
        let mime = payload
            .mime_type
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or("image/png");
        parts.push(serde_json::json!({
            "inlineData": {
                "mimeType": mime,
                "data": img_b64.trim()
            }
        }));
    }
    if let Some(ref txt) = payload.text
        && !txt.trim().is_empty()
    {
        parts.push(serde_json::json!({ "text": txt.trim() }));
    }

    if parts.is_empty() {
        return Err((
            StatusCode::BAD_REQUEST,
            "No payslip text, PDF, or image provided.".to_string(),
        ));
    }

    let model = std::env::var("GEMINI_MODEL").unwrap_or_else(|_| "gemini-flash-latest".to_string());
    let url = format!(
        "https://generativelanguage.googleapis.com/v1beta/models/{}:generateContent",
        model
    );

    let request_body = serde_json::json!({
        "systemInstruction": { "parts": [{ "text": system_instructions }] },
        "contents": [{ "parts": parts }],
        "generationConfig": {
            "responseMimeType": "application/json",
            "thinkingConfig": { "thinkingBudget": 0 }
        }
    });

    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(45))
        .build()
        .unwrap_or_else(|_| reqwest::Client::new());
    let res = client
        .post(&url)
        .header("x-goog-api-key", &state.gemini_api_key)
        .json(&request_body)
        .send()
        .await
        .map_err(|e| {
            let msg = format!("Gemini request failed: {}", e);
            tracing::error!("[PayrollParse] {}", msg);
            sentry::capture_message(&msg, sentry::Level::Error);
            (StatusCode::BAD_GATEWAY, msg)
        })?;

    if !res.status().is_success() {
        let status = res.status();
        let err_body = res.text().await.unwrap_or_default();
        let msg = format!("Gemini error ({}): {}", status, err_body);
        tracing::error!("[PayrollParse] {}", msg);
        sentry::capture_message(&msg, sentry::Level::Error);
        return Err((StatusCode::BAD_GATEWAY, msg));
    }

    let resp_json: serde_json::Value = res.json().await.map_err(|e| {
        let msg = format!("Failed to decode Gemini response JSON: {}", e);
        tracing::error!("[PayrollParse] {}", msg);
        sentry::capture_message(&msg, sentry::Level::Error);
        (StatusCode::INTERNAL_SERVER_ERROR, msg)
    })?;

    let raw_text = resp_json["candidates"][0]["content"]["parts"][0]["text"]
        .as_str()
        .unwrap_or("{}");

    let cleaned = raw_text
        .trim()
        .trim_start_matches("```json")
        .trim_start_matches("```")
        .trim_end_matches("```")
        .trim();

    let draft: ParsedPayrollDraft = serde_json::from_str(cleaned).map_err(|e| {
        let msg = format!("Failed to parse Gemini JSON: {} ({})", e, cleaned);
        tracing::error!("[PayrollParse] {}", msg);
        sentry::capture_message(&msg, sentry::Level::Error);
        (StatusCode::UNPROCESSABLE_ENTITY, msg)
    })?;

    Ok(Json(serde_json::json!({
        "success": true,
        "draft": draft,
        "usage": {
            "prompt_tokens": resp_json["usageMetadata"]["promptTokenCount"].as_u64().unwrap_or(0),
            "candidates_tokens": resp_json["usageMetadata"]["candidatesTokenCount"].as_u64().unwrap_or(0),
            "total_tokens": resp_json["usageMetadata"]["totalTokenCount"].as_u64().unwrap_or(0),
        }
    })))
}

/// GET /api/payroll/records?year=2026
pub async fn get_payroll_records(
    auth: AuthUser,
    Query(query): Query<YearQuery>,
    State(state): State<Arc<AppState>>,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    let year = query.year.unwrap_or(2026);
    let records = load_payroll_records_for_year(&state.pool, &auth.user_id, year)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    let totals = summarize_payroll_records(&records, false);
    Ok(Json(serde_json::json!({
        "tax_year": year,
        "records": records,
        "totals": totals,
    })))
}

/// POST /api/payroll/records
pub async fn upsert_payroll_record(
    auth: AuthUser,
    State(state): State<Arc<AppState>>,
    Json(payload): Json<UpsertPayrollRecordRequest>,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    let tax_year = parse_tax_year_from_pay_month(&payload.pay_month).ok_or_else(|| {
        (
            StatusCode::BAD_REQUEST,
            "Invalid pay_month format (expected YYYY-MM)".to_string(),
        )
    })?;

    let id = Uuid::new_v4().to_string();
    let line_items_json = payload
        .line_items
        .as_ref()
        .and_then(|items| serde_json::to_string(items).ok());
    let source_type = payload.source_type.unwrap_or_else(|| "MANUAL".to_string());

    sqlx::query(
        r#"
        INSERT INTO payroll_records (
            id, user_id, tax_year, pay_month, employer_name,
            gross_salary, bonus, other_income, tax_withheld, social_security,
            pvd_employee, pvd_employer, other_deductions, net_pay,
            line_items_json, source_type, note, updated_at
        ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, CURRENT_TIMESTAMP)
        ON CONFLICT(user_id, pay_month) DO UPDATE SET
            tax_year = excluded.tax_year,
            employer_name = excluded.employer_name,
            gross_salary = excluded.gross_salary,
            bonus = excluded.bonus,
            other_income = excluded.other_income,
            tax_withheld = excluded.tax_withheld,
            social_security = excluded.social_security,
            pvd_employee = excluded.pvd_employee,
            pvd_employer = excluded.pvd_employer,
            other_deductions = excluded.other_deductions,
            net_pay = excluded.net_pay,
            line_items_json = COALESCE(excluded.line_items_json, payroll_records.line_items_json),
            source_type = excluded.source_type,
            note = excluded.note,
            updated_at = CURRENT_TIMESTAMP
        "#,
    )
    .bind(&id)
    .bind(&auth.user_id)
    .bind(tax_year)
    .bind(payload.pay_month.trim())
    .bind(&payload.employer_name)
    .bind(payload.gross_salary)
    .bind(payload.bonus)
    .bind(payload.other_income)
    .bind(payload.tax_withheld)
    .bind(payload.social_security)
    .bind(payload.pvd_employee)
    .bind(payload.pvd_employer)
    .bind(payload.other_deductions)
    .bind(payload.net_pay)
    .bind(&line_items_json)
    .bind(&source_type)
    .bind(&payload.note)
    .execute(&state.pool)
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    Ok(Json(
        serde_json::json!({ "success": true, "pay_month": payload.pay_month }),
    ))
}

/// DELETE /api/payroll/records/{id}
pub async fn delete_payroll_record(
    auth: AuthUser,
    Path(id): Path<String>,
    State(state): State<Arc<AppState>>,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    sqlx::query("DELETE FROM payroll_records WHERE id = ?1 AND user_id = ?2")
        .bind(&id)
        .bind(&auth.user_id)
        .execute(&state.pool)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    Ok(Json(serde_json::json!({ "success": true })))
}

/// PUT /api/tax/profile/{year}
pub async fn update_tax_profile(
    auth: AuthUser,
    Path(year): Path<i32>,
    State(state): State<Arc<AppState>>,
    Json(payload): Json<UpdateTaxProfileRequest>,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    let id = Uuid::new_v4().to_string();
    let ann_int: i64 = if payload.annualize_projection { 1 } else { 0 };

    sqlx::query(
        r#"
        INSERT INTO tax_profiles (
            id, user_id, tax_year, income_40_2, tax_withheld_40_2, personal_allowance,
            spouse_allowance, child_allowance, parent_allowance, disabled_allowance,
            parent_health_insurance, life_insurance, health_insurance, pension_insurance,
            home_loan_interest, political_party_donation, easy_e_receipt,
            domestic_travel_allowance, donation_general, donation_education_2x,
            other_deduction, nsf_contribution, pregnancy_childbirth, social_enterprise,
            thai_esgx, home_construction, art_purchase, annualize_projection, updated_at
        ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22, ?23, ?24, ?25, ?26, ?27, ?28, CURRENT_TIMESTAMP)
        ON CONFLICT(user_id, tax_year) DO UPDATE SET
            income_40_2 = excluded.income_40_2,
            tax_withheld_40_2 = excluded.tax_withheld_40_2,
            personal_allowance = excluded.personal_allowance,
            spouse_allowance = excluded.spouse_allowance,
            child_allowance = excluded.child_allowance,
            parent_allowance = excluded.parent_allowance,
            disabled_allowance = excluded.disabled_allowance,
            parent_health_insurance = excluded.parent_health_insurance,
            life_insurance = excluded.life_insurance,
            health_insurance = excluded.health_insurance,
            pension_insurance = excluded.pension_insurance,
            home_loan_interest = excluded.home_loan_interest,
            political_party_donation = excluded.political_party_donation,
            easy_e_receipt = excluded.easy_e_receipt,
            domestic_travel_allowance = excluded.domestic_travel_allowance,
            donation_general = excluded.donation_general,
            donation_education_2x = excluded.donation_education_2x,
            other_deduction = excluded.other_deduction,
            nsf_contribution = excluded.nsf_contribution,
            pregnancy_childbirth = excluded.pregnancy_childbirth,
            social_enterprise = excluded.social_enterprise,
            thai_esgx = excluded.thai_esgx,
            home_construction = excluded.home_construction,
            art_purchase = excluded.art_purchase,
            annualize_projection = excluded.annualize_projection,
            updated_at = CURRENT_TIMESTAMP
        "#,
    )
    .bind(&id)
    .bind(&auth.user_id)
    .bind(year)
    .bind(payload.income_40_2)
    .bind(payload.tax_withheld_40_2)
    .bind(payload.personal_allowance)
    .bind(payload.spouse_allowance)
    .bind(payload.child_allowance)
    .bind(payload.parent_allowance)
    .bind(payload.disabled_allowance)
    .bind(payload.parent_health_insurance)
    .bind(payload.life_insurance)
    .bind(payload.health_insurance)
    .bind(payload.pension_insurance)
    .bind(payload.home_loan_interest)
    .bind(payload.political_party_donation)
    .bind(payload.easy_e_receipt)
    .bind(payload.domestic_travel_allowance)
    .bind(payload.donation_general)
    .bind(payload.donation_education_2x)
    .bind(payload.other_deduction)
    .bind(payload.nsf_contribution)
    .bind(payload.pregnancy_childbirth)
    .bind(payload.social_enterprise)
    .bind(payload.thai_esgx)
    .bind(payload.home_construction)
    .bind(payload.art_purchase)
    .bind(ann_int)
    .execute(&state.pool)
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    Ok(Json(
        serde_json::json!({ "success": true, "tax_year": year }),
    ))
}

fn summarize_payroll_records(records: &[PayrollRecord], annualize: bool) -> PayrollYtdTotals {
    let mut totals = PayrollYtdTotals::default();
    for r in records {
        totals.gross_salary += r.gross_salary;
        totals.bonus += r.bonus;
        totals.other_income += r.other_income;
        totals.tax_withheld += r.tax_withheld;
        totals.social_security += r.social_security;
        totals.pvd_employee += r.pvd_employee;
        totals.pvd_employer += r.pvd_employer;
        totals.other_deductions += r.other_deductions;
        totals.net_pay += r.net_pay;
    }

    if annualize && !records.is_empty() && records.len() < 12 {
        let missing_months = (12 - records.len()) as f64;
        if let Some(latest) = records.last() {
            totals.gross_salary += latest.gross_salary * missing_months;
            totals.other_income += latest.other_income * missing_months;
            totals.tax_withheld += latest.tax_withheld * missing_months;
            totals.social_security += latest.social_security * missing_months;
            totals.pvd_employee += latest.pvd_employee * missing_months;
            totals.pvd_employer += latest.pvd_employer * missing_months;
            totals.other_deductions += latest.other_deductions * missing_months;
            totals.net_pay += latest.net_pay * missing_months;
        }
    }

    totals.gross_salary = round2(totals.gross_salary);
    totals.bonus = round2(totals.bonus);
    totals.other_income = round2(totals.other_income);
    totals.total_income_40_1 = round2(totals.gross_salary + totals.bonus + totals.other_income);
    totals.tax_withheld = round2(totals.tax_withheld);
    totals.social_security = round2(totals.social_security);
    totals.pvd_employee = round2(totals.pvd_employee);
    totals.pvd_employer = round2(totals.pvd_employer);
    totals.other_deductions = round2(totals.other_deductions);
    totals.net_pay = round2(totals.net_pay);
    totals
}

/// GET /api/tax/summary?year=2026
pub async fn get_tax_summary(
    auth: AuthUser,
    Query(query): Query<YearQuery>,
    State(state): State<Arc<AppState>>,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    let year = query.year.unwrap_or(2026);
    let records = load_payroll_records_for_year(&state.pool, &auth.user_id, year)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    let profile = load_or_default_tax_profile(&state.pool, &auth.user_id, year)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    let use_projection = query.project.unwrap_or(profile.annualize_projection);
    let extra_bonus = query.expected_bonus.unwrap_or(0.0).max(0.0);
    let mut totals = summarize_payroll_records(&records, use_projection);
    if extra_bonus > 0.0 {
        totals.bonus = round2(totals.bonus + extra_bonus);
        totals.total_income_40_1 = round2(totals.gross_salary + totals.bonus + totals.other_income);
    }
    let portfolio_purchases = load_portfolio_tax_purchases(&state.pool, &auth.user_id, year).await;

    let empty_portfolio = PortfolioTaxPurchases {
        rmf_amount: 0.0,
        thai_esg_amount: 0.0,
        ssf_amount: 0.0,
    };

    let (income_tax_baseline, _) = calculate_thai_pit(&totals, &profile, &empty_portfolio);
    let (with_portfolio, quotas) = calculate_thai_pit(&totals, &profile, &portfolio_purchases);

    let is_projected = use_projection && !records.is_empty() && records.len() < 12;
    let projected_months_added = if is_projected { 12 - records.len() } else { 0 };

    Ok(Json(TaxSummaryResponse {
        tax_year: year,
        months_recorded: records.len(),
        is_projected,
        projected_months_added,
        expected_bonus: round2(extra_bonus),
        rules: TaxYearRules::for_year(year),
        payroll_totals: totals,
        profile,
        portfolio_purchases,
        income_tax_baseline,
        with_portfolio,
        quotas,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_thai_pit_matches_real_2568_pnd90_pvd_split() {
        // อ้างอิงตัวเลขจริงจาก ภ.ง.ด.90 ปีภาษี 2568:
        // 40(1) = 875,438, PVD = 46,020 (เกิน 10k = 36,020, ไม่เกิน 10k = 10,000), 40(2) = 60,000
        let totals = PayrollYtdTotals {
            gross_salary: 875_438.0,
            total_income_40_1: 875_438.0,
            tax_withheld: 51_563.0,
            social_security: 9_000.0,
            pvd_employee: 46_020.0,
            ..Default::default()
        };
        let mut profile = TaxProfile::default_for("u1", 2025);
        profile.income_40_2 = 60_000.0;
        profile.tax_withheld_40_2 = 1_800.0;
        profile.parent_allowance = 60_000.0;
        profile.disabled_allowance = 60_000.0;
        profile.life_insurance = 38_496.0;
        profile.health_insurance = 25_000.0;
        profile.home_loan_interest = 78_499.28;
        profile.easy_e_receipt = 20_857.66;
        profile.domestic_travel_allowance = 1_399.0;

        let portfolio = PortfolioTaxPurchases {
            rmf_amount: 0.0,
            thai_esg_amount: 0.0,
            ssf_amount: 0.0,
        };

        let (res, _quotas) = calculate_thai_pit(&totals, &profile, &portfolio);

        assert!((res.pvd_exempt_over_10k - 36_020.0).abs() < 0.01);
        assert!((res.pvd_allowance_up_to_10k - 10_000.0).abs() < 0.01);
        assert!((res.income_after_expense - 799_418.0).abs() < 0.01);
        assert!((res.total_allowances - 363_251.94).abs() < 0.01);
        assert!((res.net_taxable_income - 436_166.06).abs() < 0.01);
        assert!((res.tax_payable - 21_116.61).abs() < 0.02);
        assert!((res.net_tax_due_or_refund - (-32_246.39)).abs() < 0.02);
    }

    #[test]
    fn test_portfolio_rmf_and_thaiesg_quotas_and_caps() {
        let totals = PayrollYtdTotals {
            gross_salary: 1_000_000.0,
            total_income_40_1: 1_000_000.0,
            pvd_employee: 100_000.0,
            social_security: 10_500.0,
            ..Default::default()
        };
        let profile = TaxProfile::default_for("u1", 2026);
        let portfolio = PortfolioTaxPurchases {
            rmf_amount: 200_000.0,
            thai_esg_amount: 150_000.0,
            ssf_amount: 50_000.0, // ปี 2026 ไม่มี SSF แล้ว ต้องไม่นำมาหัก
        };

        let (res, quotas) = calculate_thai_pit(&totals, &profile, &portfolio);
        assert!((quotas.rmf_max_quota - 300_000.0).abs() < 0.01);
        assert!((quotas.thai_esg_max_quota - 300_000.0).abs() < 0.01);
        assert!((res.portfolio_tax_fund_deduction - 350_000.0).abs() < 0.01);
    }
}
