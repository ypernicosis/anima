use super::*;

#[test]
fn find_lists_the_edge_cuts_shapes_of_a_board_with_their_corners() {
    use crate::pcb::item::Drawing;
    use crate::pcb::layer::{EDGE_CUTS, F_SILKS};
    use crate::pcb::shape::ShapeType;
    let engine = Engine::open(&copied("pic_programmer", "pic_programmer")).unwrap();
    let (expected, silk_count, edge_count) = {
        let board = &engine.design().board.as_ref().unwrap().1;
        let expected: Vec<Vec<f64>> = board
            .drawings
            .iter()
            .filter_map(|drawing| match drawing {
                Drawing::Shape(shape) if shape.layer == EDGE_CUTS && shape.base.shape == ShapeType::Segment => Some(vec![
                    mm(shape.base.start.x.into()),
                    mm(shape.base.start.y.into()),
                    mm(shape.base.end.x.into()),
                    mm(shape.base.end.y.into()),
                ]),
                _ => None,
            })
            .collect();
        let silk_count = board.drawings.iter().filter(|drawing| matches!(drawing, Drawing::Shape(shape) if shape.layer == F_SILKS)).count();
        let edge_count = board.drawings.iter().filter(|drawing| matches!(drawing, Drawing::Shape(shape) if shape.layer == EDGE_CUTS)).count();
        (expected, silk_count, edge_count)
    };
    assert_eq!(edge_count, 5, "pic_programmer outline is five Edge.Cuts lines");
    assert_eq!(expected.len(), edge_count);
    fn text<'a>(row: &'a Row, field: &str) -> Option<&'a str> {
        row.0.iter().find(|(name, _)| *name == field).and_then(|(_, cell)| match cell {
            Cell::Text(text) => Some(text.as_str()),
            _ => None,
        })
    }
    let found = engine
        .ax()
        .find(&Query { kind: Some(Kind::Shape), layer: Some("Edge.Cuts".into()), fields: vec!["layer".into(), "shape".into(), "points".into()], ..Query::default() })
        .unwrap();
    assert_eq!(found.kind, Kind::Shape);
    assert_eq!(found.matches, edge_count, "the Edge.Cuts shapes are listed");
    for row in &found.rows {
        assert_eq!(text(row, "layer"), Some("Edge.Cuts"), "the layer filter keeps only Edge.Cuts");
    }
    let mut shown: Vec<Vec<f64>> = found
        .rows
        .iter()
        .filter(|row| text(row, "shape") == Some("line"))
        .filter_map(|row| row.0.iter().find(|(name, _)| *name == "points").and_then(|(_, cell)| match cell {
            Cell::Numbers(numbers) => Some(numbers.clone()),
            _ => None,
        }))
        .collect();
    let mut wanted = expected;
    shown.sort_by(|a, b| a.partial_cmp(b).unwrap());
    wanted.sort_by(|a, b| a.partial_cmp(b).unwrap());
    assert_eq!(shown, wanted, "line corners match the board file corners, rounded to mm rows");
    let silk = engine.ax().find(&Query { kind: Some(Kind::Shape), layer: Some("F.SilkS".into()), ..Query::default() }).unwrap();
    assert_eq!(silk.matches, silk_count, "the layer filter counts the silk shapes of the board file");
}
