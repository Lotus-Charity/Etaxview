<?xml version="1.0" encoding="UTF-8"?>
<xsl:stylesheet version="1.0" xmlns:xsl="http://www.w3.org/1999/XSL/Transform">
<xsl:decimal-format name="v" decimal-separator="," grouping-separator="."/>
<xsl:template name="so"><xsl:param name="x"/><xsl:if test="$x != '' and number($x) = number($x)"><xsl:value-of select="format-number($x,'#.##0,######','v')"/></xsl:if></xsl:template>
<xsl:template name="dong"><xsl:param name="nhan"/><xsl:param name="gt"/><xsl:if test="$gt != ''"><div style="margin:3px 0"><xsl:value-of select="$nhan"/>: <b><xsl:value-of select="$gt"/></b></div></xsl:if></xsl:template>
<xsl:template match="/">
<xsl:for-each select="//*[local-name()='DLHDon']">
<xsl:variable name="c" select="TTChung"/>
<xsl:variable name="b" select="NDHDon/NBan"/>
<xsl:variable name="m" select="NDHDon/NMua"/>
<xsl:variable name="t" select="NDHDon/TToan"/>
<div style="text-align:center">
<div style="font-size:18pt;font-weight:bold;text-transform:uppercase"><xsl:value-of select="$c/THDon"/></div>
<div style="font-style:italic;margin-top:4px">Ngày <xsl:value-of select="substring($c/NLap,9,2)"/> tháng <xsl:value-of select="substring($c/NLap,6,2)"/> năm <xsl:value-of select="substring($c/NLap,1,4)"/></div>
<xsl:if test="../MCCQT != ''"><div style="margin-top:4px">Mã của cơ quan thuế: <b><xsl:value-of select="../MCCQT"/></b></div></xsl:if>
<div style="margin:4px 0 14px">Ký hiệu: <b><xsl:value-of select="$c/KHMSHDon"/><xsl:value-of select="$c/KHHDon"/></b>&#160;&#160;&#160;Số: <b><xsl:value-of select="$c/SHDon"/></b></div>
</div>
<div style="border-top:1px solid #000;padding:8px 0">
<xsl:call-template name="dong"><xsl:with-param name="nhan">Đơn vị bán</xsl:with-param><xsl:with-param name="gt" select="$b/Ten"/></xsl:call-template>
<xsl:call-template name="dong"><xsl:with-param name="nhan">Mã số thuế</xsl:with-param><xsl:with-param name="gt" select="$b/MST"/></xsl:call-template>
<xsl:call-template name="dong"><xsl:with-param name="nhan">Địa chỉ</xsl:with-param><xsl:with-param name="gt" select="$b/DChi"/></xsl:call-template>
<xsl:call-template name="dong"><xsl:with-param name="nhan">Điện thoại</xsl:with-param><xsl:with-param name="gt" select="$b/SDThoai"/></xsl:call-template>
<xsl:call-template name="dong"><xsl:with-param name="nhan">Số tài khoản</xsl:with-param><xsl:with-param name="gt" select="normalize-space(concat($b/STKNHang,' ',$b/TNHang))"/></xsl:call-template>
</div>
<div style="border-top:1px solid #000;padding:8px 0">
<xsl:call-template name="dong"><xsl:with-param name="nhan">Đơn vị mua</xsl:with-param><xsl:with-param name="gt" select="$m/Ten"/></xsl:call-template>
<xsl:call-template name="dong"><xsl:with-param name="nhan">Người mua hàng</xsl:with-param><xsl:with-param name="gt" select="$m/HVTNMHang"/></xsl:call-template>
<xsl:call-template name="dong"><xsl:with-param name="nhan">Mã số thuế</xsl:with-param><xsl:with-param name="gt" select="$m/MST"/></xsl:call-template>
<xsl:call-template name="dong"><xsl:with-param name="nhan">Địa chỉ</xsl:with-param><xsl:with-param name="gt" select="$m/DChi"/></xsl:call-template>
<xsl:call-template name="dong"><xsl:with-param name="nhan">Hình thức thanh toán</xsl:with-param><xsl:with-param name="gt" select="$c/HTTToan"/></xsl:call-template>
<xsl:if test="$c/DVTTe != '' and $c/DVTTe != 'VND'"><xsl:call-template name="dong"><xsl:with-param name="nhan">Tiền tệ</xsl:with-param><xsl:with-param name="gt" select="concat($c/DVTTe,', tỷ giá ',$c/TGia)"/></xsl:call-template></xsl:if>
</div>
<table class="tkhai_table" style="width:100%">
<thead><tr style="text-align:center;font-weight:bold"><td>STT</td><td>Tên hàng hoá, dịch vụ</td><td>ĐVT</td><td>Số lượng</td><td>Đơn giá</td><td>Chiết khấu</td><td>Thành tiền</td><td>Thuế suất</td></tr></thead>
<tbody>
<xsl:for-each select="NDHDon/DSHHDVu/HHDVu"><tr>
<td style="text-align:center"><xsl:value-of select="STT"/></td><td><xsl:value-of select="THHDVu"/></td><td style="text-align:center"><xsl:value-of select="DVTinh"/></td>
<td style="text-align:right"><xsl:call-template name="so"><xsl:with-param name="x" select="SLuong"/></xsl:call-template></td>
<td style="text-align:right"><xsl:call-template name="so"><xsl:with-param name="x" select="DGia"/></xsl:call-template></td>
<td style="text-align:right"><xsl:call-template name="so"><xsl:with-param name="x" select="STCKhau"/></xsl:call-template></td>
<td style="text-align:right"><xsl:call-template name="so"><xsl:with-param name="x" select="ThTien"/></xsl:call-template></td>
<td style="text-align:center"><xsl:value-of select="TSuat"/></td></tr></xsl:for-each>
</tbody></table>
<xsl:if test="$t/THTTLTSuat/LTSuat"><table class="tkhai_table" style="width:100%;margin-top:10px"><tbody><tr style="text-align:center;font-weight:bold"><td>Tổng hợp theo thuế suất</td><td>Tiền chưa thuế</td><td>Tiền thuế</td></tr>
<xsl:for-each select="$t/THTTLTSuat/LTSuat"><tr><td style="text-align:center"><xsl:value-of select="TSuat"/></td>
<td style="text-align:right"><xsl:call-template name="so"><xsl:with-param name="x" select="ThTien"/></xsl:call-template></td>
<td style="text-align:right"><xsl:call-template name="so"><xsl:with-param name="x" select="TThue"/></xsl:call-template></td></tr></xsl:for-each></tbody></table></xsl:if>
<div style="text-align:right;margin-top:10px;line-height:1.6">
<xsl:if test="$t/TgTCThue != ''"><div>Tổng tiền chưa thuế: <b><xsl:call-template name="so"><xsl:with-param name="x" select="$t/TgTCThue"/></xsl:call-template></b></div></xsl:if>
<xsl:if test="$t/TgTThue != ''"><div>Tổng tiền thuế: <b><xsl:call-template name="so"><xsl:with-param name="x" select="$t/TgTThue"/></xsl:call-template></b></div></xsl:if>
<xsl:if test="$t/TTCKTMai != ''"><div>Chiết khấu thương mại: <b><xsl:call-template name="so"><xsl:with-param name="x" select="$t/TTCKTMai"/></xsl:call-template></b></div></xsl:if>
<div>Tổng thanh toán: <b><xsl:call-template name="so"><xsl:with-param name="x" select="$t/TgTTTBSo"/></xsl:call-template></b></div>
</div>
<div style="margin-top:6px">Số tiền viết bằng chữ: <b><i><xsl:value-of select="$t/TgTTTBChu"/></i></b></div>
</xsl:for-each>
</xsl:template>
</xsl:stylesheet>
