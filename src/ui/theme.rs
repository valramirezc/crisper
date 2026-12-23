pub const APP_CSS: &str = r#"
* {
    box-sizing: border-box;
    margin: 0;
    padding: 0;
}

html, body {
    width: 100%;
    height: 100%;
    overflow: hidden;
    background-color: #F3F5F1;
    color: #16241E;
    font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", "Inter", "Noto Sans", sans-serif;
    font-size: 14px;
    line-height: 1.4;
}

.app-shell {
    position: fixed;
    top: 0;
    right: 0;
    bottom: 0;
    left: 0;
    display: flex;
    flex-direction: column;
    width: 100%;
    max-width: 760px;
    margin: 0 auto;
    background-color: #F3F5F1;
    overflow: hidden;
}

.top-bar {
    flex-shrink: 0;
    display: flex;
    flex-direction: row;
    align-items: center;
    justify-content: space-between;
    padding: 12px 16px;
    background-color: #FFFFFF;
    border-bottom: 1px solid #E1E7DF;
}

.brand-group {
    display: flex;
    flex-direction: row;
    align-items: center;
    gap: 10px;
}

.brand-logo {
    width: 34px;
    height: 34px;
    border-radius: 10px;
    background-color: #1B7455;
    display: flex;
    align-items: center;
    justify-content: center;
    color: #FFFFFF;
}

.brand-title {
    font-size: 18px;
    font-weight: 700;
    color: #16241E;
    letter-spacing: -0.02em;
}

.brand-subtitle {
    font-size: 11px;
    color: #5C6F65;
}

.icon-btn {
    display: flex;
    flex-direction: row;
    align-items: center;
    justify-content: center;
    gap: 6px;
    padding: 7px 11px;
    border-radius: 10px;
    border: 1px solid #DCE3DA;
    background-color: #F8FAF7;
    color: #24382F;
    font-size: 12px;
    font-weight: 600;
    cursor: pointer;
}

.icon-btn:hover {
    background-color: #ECF1EA;
}

.content-scroll {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 14px 16px 20px 16px;
    display: flex;
    flex-direction: column;
    gap: 12px;
}


.toast-bar {
    flex-shrink: 0;
    margin: 0 16px 8px 16px;
    padding: 9px 12px;
    border-radius: 10px;
    background-color: #16241E;
    color: #FFFFFF;
    font-size: 12px;
    font-weight: 600;
    display: flex;
    flex-direction: row;
    align-items: center;
    justify-content: space-between;
}

.bottom-nav {
    flex-shrink: 0;
    display: flex;
    flex-direction: row;
    align-items: stretch;
    justify-content: space-around;
    background-color: #FFFFFF;
    border-top: 1px solid #E1E7DF;
    padding: 6px 6px 8px 6px;
    gap: 4px;
}

.nav-item {
    flex: 1;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 3px;
    padding: 6px 4px;
    border-radius: 10px;
    border: none;
    background-color: transparent;
    color: #5C6F65;
    font-size: 11px;
    font-weight: 600;
    cursor: pointer;
}

.nav-item-active {
    background-color: #E7F3EE;
    color: #166549;
}

.nav-badge-row {
    display: flex;
    flex-direction: row;
    align-items: center;
    gap: 3px;
}

.nav-badge {
    background-color: #C93B2B;
    color: #FFFFFF;
    font-size: 10px;
    font-weight: 700;
    padding: 1px 5px;
    border-radius: 999px;
}

/* Cards & surfaces */
.card {
    background-color: #FFFFFF;
    border: 1px solid #E1E7DF;
    border-radius: 14px;
    padding: 14px;
    display: flex;
    flex-direction: column;
    gap: 10px;
}

.card-urgent {
    border-left: 4px solid #C93B2B;
}

.card-soon {
    border-left: 4px solid #C7770A;
}

.card-fresh {
    border-left: 4px solid #1B7455;
}

.hero-grid {
    display: flex;
    flex-direction: row;
    gap: 8px;
}

.stat-tile {
    flex: 1;
    background-color: #FFFFFF;
    border: 1px solid #E1E7DF;
    border-radius: 12px;
    padding: 10px 12px;
    display: flex;
    flex-direction: column;
    gap: 2px;
}

.stat-tile-danger {
    background-color: #FDF0EE;
    border-color: #F3CBC5;
}

.stat-tile-warn {
    background-color: #FEF7E8;
    border-color: #F3D9A6;
}

.stat-tile-ok {
    background-color: #EAF5F0;
    border-color: #C2E1D3;
}

.stat-value {
    font-size: 20px;
    font-weight: 800;
    color: #16241E;
}

.stat-value-danger { color: #B42E1F; }
.stat-value-warn { color: #9F5B00; }
.stat-value-ok { color: #166549; }

.stat-label {
    font-size: 11px;
    font-weight: 600;
    color: #5C6F65;
}

.section-header {
    display: flex;
    flex-direction: row;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
}

.section-title {
    font-size: 15px;
    font-weight: 700;
    color: #16241E;
}

.muted {
    color: #5C6F65;
    font-size: 12px;
}

/* Badges & Pills */
.pill-row {
    display: flex;
    flex-direction: row;
    flex-wrap: wrap;
    gap: 6px;
}

.pill {
    padding: 5px 11px;
    border-radius: 999px;
    border: 1px solid #D7DFD4;
    background-color: #FFFFFF;
    color: #364B41;
    font-size: 12px;
    font-weight: 600;
    cursor: pointer;
}

.pill-active {
    background-color: #1B7455;
    border-color: #1B7455;
    color: #FFFFFF;
}

.badge {
    display: inline-flex;
    align-items: center;
    padding: 2px 8px;
    border-radius: 999px;
    font-size: 11px;
    font-weight: 700;
}

.urgency-expired {
    background-color: #C93B2B;
    color: #FFFFFF;
}

.urgency-critical {
    background-color: #FDECE9;
    color: #B42E1F;
    border: 1px solid #F2C4BC;
}

.urgency-soon {
    background-color: #FEF4E1;
    color: #9A5800;
    border: 1px solid #F1D399;
}

.urgency-upcoming {
    background-color: #E7F4F8;
    color: #165B75;
    border: 1px solid #BBDDE8;
}

.urgency-fresh {
    background-color: #E7F3EE;
    color: #166549;
    border: 1px solid #BFDED0;
}

.badge-neutral {
    background-color: #EFF2ED;
    color: #465950;
}

/* Shelf-life bar */
.bar-track {
    width: 100%;
    height: 6px;
    border-radius: 999px;
    background-color: #E9EDE7;
    overflow: hidden;
}

.bar-fill-danger { height: 100%; background-color: #C93B2B; border-radius: 999px; }
.bar-fill-warn { height: 100%; background-color: #D4810F; border-radius: 999px; }
.bar-fill-ok { height: 100%; background-color: #1B7455; border-radius: 999px; }
.bar-fill-info { height: 100%; background-color: #1F7694; border-radius: 999px; }

/* Inputs & Buttons */
.input {
    width: 100%;
    padding: 9px 12px;
    border-radius: 10px;
    border: 1px solid #CFD8CC;
    background-color: #FFFFFF;
    color: #16241E;
    font-size: 13px;
}

.input-sm {
    padding: 6px 10px;
    font-size: 12px;
}

.field-label {
    font-size: 11px;
    font-weight: 700;
    color: #43574D;
    text-transform: uppercase;
    letter-spacing: 0.04em;
}

.field-col {
    display: flex;
    flex-direction: column;
    gap: 5px;
    flex: 1;
}

.form-row {
    display: flex;
    flex-direction: row;
    gap: 10px;
    align-items: flex-end;
}

.btn {
    padding: 8px 13px;
    border-radius: 10px;
    border: 1px solid #D3DBD0;
    background-color: #FFFFFF;
    color: #1F322A;
    font-size: 12px;
    font-weight: 700;
    cursor: pointer;
    display: inline-flex;
    flex-direction: row;
    align-items: center;
    justify-content: center;
    gap: 5px;
}

.btn:hover {
    background-color: #EFF3ED;
}

.btn-primary {
    background-color: #1B7455;
    border-color: #1B7455;
    color: #FFFFFF;
}

.btn-primary:hover {
    background-color: #145D43;
}

.btn-danger {
    background-color: #FDF0EE;
    border-color: #F2C4BC;
    color: #B42E1F;
}

.btn-warn {
    background-color: #FEF4E1;
    border-color: #F1D399;
    color: #9A5800;
}

.btn-sm {
    padding: 5px 9px;
    font-size: 11px;
    border-radius: 8px;
}

/* Item rows */
.item-top {
    display: flex;
    flex-direction: row;
    align-items: flex-start;
    justify-content: space-between;
    gap: 8px;
}

.item-name {
    font-size: 15px;
    font-weight: 700;
    color: #16241E;
}

.item-meta {
    display: flex;
    flex-direction: row;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
    font-size: 12px;
    color: #5C6F65;
}

.item-actions {
    display: flex;
    flex-direction: row;
    flex-wrap: wrap;
    gap: 6px;
    align-items: center;
}

/* Segmented tabs */
.seg-tabs {
    display: flex;
    flex-direction: row;
    background-color: #E7ECE4;
    border-radius: 11px;
    padding: 3px;
    gap: 3px;
}

.seg-tab {
    flex: 1;
    padding: 7px 10px;
    border-radius: 9px;
    border: none;
    background-color: transparent;
    color: #465950;
    font-size: 12px;
    font-weight: 700;
    cursor: pointer;
    text-align: center;
}

.seg-tab-active {
    background-color: #FFFFFF;
    color: #166549;
}

/* Score rows */
.score-row {
    display: flex;
    flex-direction: row;
    align-items: center;
    gap: 8px;
    font-size: 11px;
}

.score-label {
    width: 96px;
    color: #4A5E54;
    font-weight: 600;
}

.score-val {
    width: 40px;
    text-align: right;
    color: #16241E;
    font-weight: 700;
}

.reason-list {
    display: flex;
    flex-direction: row;
    flex-wrap: wrap;
    gap: 5px;
}

.reason-chip {
    background-color: #F2F6F1;
    color: #294A3D;
    border: 1px solid #DAE3D9;
    border-radius: 8px;
    padding: 2px 7px;
    font-size: 11px;
    font-weight: 600;
}

.grocery-row {
    display: flex;
    flex-direction: row;
    align-items: flex-start;
    justify-content: space-between;
    gap: 10px;
    padding: 10px 0;
    border-bottom: 1px solid #EDF1EB;
}

.grocery-row-last {
    border-bottom: none;
}

.empty-state {
    padding: 28px 18px;
    text-align: center;
    color: #5C6F65;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 8px;
}

.alert-banner {
    background-color: #FDF0EE;
    border: 1px solid #F2C4BC;
    border-radius: 12px;
    padding: 10px 12px;
    display: flex;
    flex-direction: row;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    color: #8E2417;
    font-size: 12px;
    font-weight: 600;
}

.divider {
    height: 1px;
    background-color: #E5EAE3;
    width: 100%;
}

.text-strike {
    text-decoration: line-through;
    color: #7D8E85;
}
"#;
