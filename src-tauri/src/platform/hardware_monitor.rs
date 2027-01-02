//! Asks LibreHardwareMonitor for temperatures. Windows keeps those of most
//! processors to itself: reading them takes a driver, which this free program
//! brings. Its "Remote Web Server" hands out all readings as one tree of JSON.

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::time::Duration;

use serde_json::Value;

/// It runs on this computer, so it is there at once or not at all.
const CONNECT: Duration = Duration::from_millis(100);
const ANSWER: Duration = Duration::from_millis(500);
/// Far more than the readings of any computer.
const MAX_REPLY: u64 = 8 * 1024 * 1024;

/// Degrees Celsius of the processor and the graphics card.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Temperatures {
    pub cpu: Option<f32>,
    pub gpu: Option<f32>,
}

/// The temperatures now; `None` when nobody answers at `address`.
pub fn read(address: SocketAddr) -> Option<Temperatures> {
    let mut stream = TcpStream::connect_timeout(&address, CONNECT).ok()?;
    stream.set_read_timeout(Some(ANSWER)).ok()?;
    // HTTP 1.0: the reply comes in one piece and ends with the connection.
    let request = format!("GET /data.json HTTP/1.0\r\nHost: {address}\r\n\r\n");
    stream.write_all(request.as_bytes()).ok()?;
    let mut reply = Vec::new();
    stream.take(MAX_REPLY).read_to_end(&mut reply).ok()?;
    let reply = String::from_utf8_lossy(&reply);
    let (_, body) = reply.split_once("\r\n\r\n")?;
    Some(find(&serde_json::from_str(body).ok()?))
}

struct Sensor<'a> {
    /// Such as `/amdcpu/0/temperature/2`.
    id: &'a str,
    name: &'a str,
    value: f32,
}

fn find(tree: &Value) -> Temperatures {
    let mut sensors = Vec::new();
    collect(tree, &mut sensors);
    Temperatures {
        cpu: pick(&sensors, "cpu/", &["Package", "Tctl"]),
        gpu: pick(&sensors, "/gpu", &["GPU Core"]),
    }
}

fn collect<'a>(node: &'a Value, sensors: &mut Vec<Sensor<'a>>) {
    if node["Type"] == "Temperature"
        && let (Some(id), Some(name), Some(value)) = (
            node["SensorId"].as_str(),
            node["Text"].as_str(),
            value(node),
        )
    {
        sensors.push(Sensor { id, name, value });
    }
    for child in node["Children"].as_array().into_iter().flatten() {
        collect(child, sensors);
    }
}

fn value(node: &Value) -> Option<f32> {
    if let Some(value) = node["RawValue"].as_f64() {
        return Some(value as f32);
    }
    // Older versions only have text, such as "45,1 °C" where a comma is usual.
    let number = node["Value"].as_str()?.split_whitespace().next()?;
    number.replace(',', ".").parse().ok()
}

/// The sensor that stands for the whole chip, or else its hottest one.
fn pick(sensors: &[Sensor], chip: &str, whole: &[&str]) -> Option<f32> {
    let of_chip = || {
        let own = sensors.iter().filter(|sensor| sensor.id.contains(chip));
        // "Distance to TjMax" is how far a core is from too hot.
        own.filter(|sensor| !sensor.name.contains("Distance"))
    };
    of_chip()
        .find(|sensor| whole.iter().any(|name| sensor.name.contains(name)))
        .map(|sensor| sensor.value)
        .or_else(|| of_chip().map(|sensor| sensor.value).reduce(f32::max))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::net::TcpListener;
    use std::thread;

    fn sensor(id: &str, name: &str, value: f32) -> Value {
        json!({ "Text": name, "SensorId": id, "Type": "Temperature", "RawValue": value })
    }

    fn computer(sensors: Vec<Value>) -> Value {
        json!({ "Text": "Sensor", "Children": [{ "Text": "PC", "Children": sensors }] })
    }

    #[test]
    fn prefers_the_sensor_of_the_whole_chip() {
        let tree = computer(vec![
            sensor("/amdcpu/0/temperature/3", "CCD1 (Tdie)", 71.0),
            sensor("/amdcpu/0/temperature/2", "Core (Tctl/Tdie)", 64.5),
            sensor("/gpu-nvidia/0/temperature/2", "GPU Hot Spot", 60.0),
            sensor("/gpu-nvidia/0/temperature/0", "GPU Core", 50.0),
            sensor("/nvme/0/temperature/0", "Temperature", 90.0),
        ]);
        let expected = Temperatures {
            cpu: Some(64.5),
            gpu: Some(50.0),
        };
        assert_eq!(find(&tree), expected);
    }

    #[test]
    fn falls_back_to_the_hottest_core() {
        let tree = computer(vec![
            sensor("/intelcpu/0/temperature/0", "CPU Core #1", 41.0),
            sensor("/intelcpu/0/temperature/1", "CPU Core #2", 48.0),
            sensor(
                "/intelcpu/0/temperature/9",
                "CPU Core #1 Distance to TjMax",
                59.0,
            ),
        ]);
        assert_eq!(find(&tree).cpu, Some(48.0));
        assert_eq!(find(&tree).gpu, None);
    }

    #[test]
    fn reads_the_text_of_older_versions() {
        let old = |text: &str| value(&json!({ "Value": text }));
        assert_eq!(old("45,1 °C"), Some(45.1));
        assert_eq!(old("45.0 °C"), Some(45.0));
        assert_eq!(old("-"), None);
    }

    #[test]
    #[cfg_attr(
        windows,
        ignore = "listens on the computer's own network; run it by hand with --ignored"
    )]
    fn asks_over_http() {
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = server.local_addr().unwrap();
        let body = computer(vec![sensor("/amdcpu/0/temperature/2", "Core (Tctl)", 55.0)]);
        let answering = thread::spawn(move || {
            let (mut stream, _) = server.accept().unwrap();
            let mut request = [0; 256];
            let read = stream.read(&mut request).unwrap();
            write!(stream, "HTTP/1.1 200 OK\r\nServer: x\r\n\r\n{body}").unwrap();
            String::from_utf8_lossy(&request[..read]).into_owned()
        });
        assert_eq!(read(address).unwrap().cpu, Some(55.0));
        assert!(answering.join().unwrap().starts_with("GET /data.json "));
        assert_eq!(read(address), None, "nobody listens any more");
    }
}
