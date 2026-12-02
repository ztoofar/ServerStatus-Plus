// serverstatus.js
"use strict";

var error = 0;
var lastUpdated = 0;
var serverStatus = [];

function timeSince(date) {
	if (!date) {
		return "从未.";
	}

	var seconds = Math.floor((new Date() - date) / 1000);
	var interval = Math.floor(seconds / 31536000);
	if (interval > 1) {
		return interval + " 年前.";
	}
	interval = Math.floor(seconds / 2592000);
	if (interval > 1) {
		return interval + " 月前.";
	}
	interval = Math.floor(seconds / 86400);
	if (interval > 1) {
		return interval + " 日前.";
	}
	interval = Math.floor(seconds / 3600);
	if (interval > 1) {
		return interval + " 小时前.";
	}
	interval = Math.floor(seconds / 60);
	if (interval > 1) {
		return interval + " 分钟前.";
	}
	return "几秒前.";
}

function bytesToSize(bytes, precision, si) {
	var base = si ? 1000 : 1024;
	var kilobyte = base;
	var megabyte = kilobyte * base;
	var gigabyte = megabyte * base;
	var terabyte = gigabyte * base;
	var suffix = si ? "B" : "iB";

	if (bytes < 0 || bytes < kilobyte) {
		return bytes + " B";
	}
	if (bytes < megabyte) {
		return (bytes / kilobyte).toFixed(precision) + " K" + suffix;
	}
	if (bytes < gigabyte) {
		return (bytes / megabyte).toFixed(precision) + " M" + suffix;
	}
	if (bytes < terabyte) {
		return (bytes / gigabyte).toFixed(precision) + " G" + suffix;
	}
	return (bytes / terabyte).toFixed(precision) + " T" + suffix;
}

function formatSpeed(bytes) {
	if (bytes < 1000) {
		return bytes.toFixed(0) + "B";
	}
	if (bytes < 1000 * 1000) {
		return (bytes / 1000).toFixed(0) + "K";
	}
	return (bytes / 1000 / 1000).toFixed(1) + "M";
}

function formatTraffic(bytes) {
	if (bytes < 1024) {
		return bytes.toFixed(0) + "B";
	}
	if (bytes < 1024 * 1024) {
		return (bytes / 1024).toFixed(0) + "K";
	}
	if (bytes < 1024 * 1024 * 1024) {
		return (bytes / 1024 / 1024).toFixed(1) + "M";
	}
	if (bytes < 1024 * 1024 * 1024 * 1024) {
		return (bytes / 1024 / 1024 / 1024).toFixed(2) + "G";
	}
	return (bytes / 1024 / 1024 / 1024 / 1024).toFixed(2) + "T";
}

function calcPercent(used, total) {
	if (!total || total <= 0) {
		return 0;
	}
	var pct = Math.round((used / total) * 100.0);
	if (pct < 0) {
		return 0;
	}
	if (pct > 100) {
		return 100;
	}
	return pct;
}

function setProgressBar(cell, percent) {
	var bar = cell.children[0].children[0];
	if (percent >= 90) {
		bar.className = "progress-bar progress-bar-danger";
	} else if (percent >= 80) {
		bar.className = "progress-bar progress-bar-warning";
	} else {
		bar.className = "progress-bar progress-bar-success";
	}
	bar.style.width = percent + "%";
	bar.textContent = percent + "%";
}

function setBadge(cell, className, label) {
	var bar = cell.children[0].children[0];
	bar.className = "progress-bar " + className;
	bar.style.width = "100%";
	bar.innerHTML = "<small>" + label + "</small>";
}

function createServerRow(index, zebra) {
	return (
		"<tr id=\"r" + index + "\" data-toggle=\"collapse\" data-target=\"#rt" + index + "\" class=\"accordion-toggle " + zebra + "\">" +
			"<td id=\"online4\"><div class=\"progress\"><div style=\"width: 100%;\" class=\"progress-bar progress-bar-warning\"><small>加载中</small></div></div></td>" +
			"<td id=\"name\">加载中</td>" +
			"<td id=\"type\">加载中</td>" +
			"<td id=\"location\">加载中</td>" +
			"<td id=\"uptime\">加载中</td>" +
			"<td id=\"load\">加载中</td>" +
			"<td id=\"network\">加载中</td>" +
			"<td id=\"traffic\">加载中</td>" +
			"<td id=\"cpu\"><div class=\"progress progress-striped active\"><div style=\"width: 100%;\" class=\"progress-bar progress-bar-warning\"><small>加载中</small></div></div></td>" +
			"<td id=\"memory\"><div class=\"progress progress-striped active\"><div style=\"width: 100%;\" class=\"progress-bar progress-bar-warning\"><small>加载中</small></div></div></td>" +
			"<td id=\"hdd\"><div class=\"progress progress-striped active\"><div style=\"width: 100%;\" class=\"progress-bar progress-bar-warning\"><small>加载中</small></div></div></td>" +
		"</tr>" +
		"<tr class=\"expandRow " + zebra + "\"><td colspan=\"11\"><div class=\"accordian-body collapse\" id=\"rt" + index + "\">" +
			"<div id=\"expand_mem\">加载中</div>" +
			"<div id=\"expand_swap\">加载中</div>" +
			"<div id=\"expand_hdd\">加载中</div>" +
			"<div id=\"expand_custom\">加载中</div>" +
		"</div></td></tr>"
	);
}

function uptime() {
	$.getJSON("json/stats.json", function(result) {
		$("#loading-notice").remove();
		if (result.reload) {
			setTimeout(function() {
				location.reload(true);
			}, 1000);
		}

		for (var i = 0; i < result.servers.length; i++) {
			var server = result.servers[i];
			var tableRowQuery = $("#servers tr#r" + i);
			var expandRow = $("#servers #rt" + i);
			var zebra = i % 2 ? "odd" : "even";

			if (!tableRowQuery.length) {
				$("#servers").append(createServerRow(i, zebra));
				tableRowQuery = $("#servers tr#r" + i);
				expandRow = $("#servers #rt" + i);
				serverStatus[i] = true;
			}

			var tableRow = tableRowQuery[0];
			if (error) {
				tableRow.setAttribute("data-target", "#rt" + i);
				serverStatus[i] = true;
			}

			if (server.online4) {
				setBadge(tableRow.children["online4"], "progress-bar-success", "开启");
			} else {
				setBadge(tableRow.children["online4"], "progress-bar-danger", "关闭");
			}

			tableRow.children["name"].textContent = server.name;
			tableRow.children["type"].textContent = server.type;
			tableRow.children["location"].textContent = server.location;

			if (!server.online4 && !server.online6) {
				if (serverStatus[i]) {
					tableRow.children["uptime"].textContent = "–";
					tableRow.children["load"].textContent = "–";
					tableRow.children["network"].textContent = "–";
					tableRow.children["traffic"].textContent = "–";
					setBadge(tableRow.children["cpu"], "progress-bar-danger", "关闭");
					setBadge(tableRow.children["memory"], "progress-bar-danger", "关闭");
					setBadge(tableRow.children["hdd"], "progress-bar-danger", "关闭");
					if (expandRow.hasClass("in")) {
						expandRow.collapse("hide");
					}
					tableRow.setAttribute("data-target", "");
					serverStatus[i] = false;
				}
				continue;
			}

			if (!serverStatus[i]) {
				tableRow.setAttribute("data-target", "#rt" + i);
				serverStatus[i] = true;
			}

			tableRow.children["uptime"].textContent = server.uptime;
			tableRow.children["load"].textContent = server.load === -1 ? "–" : server.load;
			tableRow.children["network"].textContent =
				formatSpeed(server.network_rx) + " | " + formatSpeed(server.network_tx);
			tableRow.children["traffic"].textContent =
				formatTraffic(server.network_in) + " | " + formatTraffic(server.network_out);

			setProgressBar(tableRow.children["cpu"], server.cpu);

			var memPercent = calcPercent(server.memory_used, server.memory_total);
			setProgressBar(tableRow.children["memory"], memPercent);
			expandRow[0].children["expand_mem"].textContent =
				"内存信息: " + bytesToSize(server.memory_used * 1024, 2) +
				" / " + bytesToSize(server.memory_total * 1024, 2);
			expandRow[0].children["expand_swap"].textContent =
				"交换分区: " + bytesToSize(server.swap_used * 1024, 2) +
				" / " + bytesToSize(server.swap_total * 1024, 2);

			var hddPercent = calcPercent(server.hdd_used, server.hdd_total);
			setProgressBar(tableRow.children["hdd"], hddPercent);
			expandRow[0].children["expand_hdd"].textContent =
				"硬盘信息: " + bytesToSize(server.hdd_used * 1024 * 1024, 2) +
				" / " + bytesToSize(server.hdd_total * 1024 * 1024, 2);

			expandRow[0].children["expand_custom"].textContent = server.custom || "";
		}

		lastUpdated = new Date(result.updated * 1000);
		error = 0;
	}).fail(function() {
		if (!error) {
			var errBar = "<div class=\"progress progress-striped active\"><div style=\"width: 100%;\" class=\"progress-bar progress-bar-error\"><small>错误</small></div></div>";
			$("#servers > tr.accordion-toggle").each(function(i) {
				var tableRow = $("#servers tr#r" + i)[0];
				var expandRow = $("#servers #rt" + i);
				setBadge(tableRow.children["online4"], "progress-bar-error", "错误");
				tableRow.children["uptime"].innerHTML = errBar;
				tableRow.children["load"].innerHTML = errBar;
				tableRow.children["network"].innerHTML = errBar;
				tableRow.children["traffic"].innerHTML = errBar;
				setBadge(tableRow.children["cpu"], "progress-bar-error", "错误");
				setBadge(tableRow.children["memory"], "progress-bar-error", "错误");
				setBadge(tableRow.children["hdd"], "progress-bar-error", "错误");
				if (expandRow.hasClass("in")) {
					expandRow.collapse("hide");
				}
				tableRow.setAttribute("data-target", "");
				serverStatus[i] = false;
			});
		}
		error = 1;
		$("#updated").text("更新错误.");
	});
}

function updateTime() {
	if (!error) {
		$("#updated").text("最后更新: " + timeSince(lastUpdated));
	}
}

uptime();
updateTime();
setInterval(uptime, 2000);
setInterval(updateTime, 500);
