# Synthetic PDF layout benchmark

| Split | Docs | Overall | NID | Table cell F1 | Table det P/R | Heading P/R/F1 | Number P/R |
|---|---:|---:|---:|---:|---:|---:|---:|
| dev | 1530 | 0.9415 | 0.9463 | 0.9502 | 0.9409/0.9836 | 0.9125/0.9733/0.9419 | 0.9766/1.0000 |
| validation | 510 | 0.9403 | 0.9490 | 0.9475 | 0.9307/0.9739 | 0.9029/0.9738/0.9370 | 0.9762/1.0000 |
| holdout | 510 | 0.9393 | 0.9501 | 0.9437 | 0.9306/0.9710 | 0.9020/0.9735/0.9364 | 0.9761/1.0000 |

| Split | Category | Docs | Overall | NID | Table F1 | Heading F1 |
|---|---|---:|---:|---:|---:|---:|
| dev | borderless_multiline | 60 | 0.8811 | 0.8812 | 0.7622 | 1.0000 |
| dev | borderless_table | 60 | 0.9798 | 0.9727 | 0.9667 | 1.0000 |
| dev | columns | 60 | 1.0000 | 1.0000 | 1.0000 | 1.0000 |
| dev | complex_spans | 60 | 0.9565 | 0.8694 | 1.0000 | 1.0000 |
| dev | cross_page_table | 60 | 0.9804 | 0.9413 | 1.0000 | 1.0000 |
| dev | empty_cells | 60 | 0.9914 | 0.9743 | 1.0000 | 1.0000 |
| dev | hard_headings | 60 | 0.9997 | 0.9990 | 1.0000 | 1.0000 |
| dev | hard_negative_heading | 60 | 1.0000 | 1.0000 | 1.0000 | 1.0000 |
| dev | headings | 90 | 1.0000 | 1.0000 | 1.0000 | 1.0000 |
| dev | irregular_borderless_table | 90 | 0.9899 | 0.9697 | 1.0000 | 1.0000 |
| dev | japanese | 60 | 0.9831 | 0.9493 | 1.0000 | 1.0000 |
| dev | japanese_business | 120 | 0.9881 | 0.9643 | 1.0000 | 1.0000 |
| dev | japanese_vertical | 60 | 0.0896 | 0.2689 | 0.0000 | 0.0000 |
| dev | mixed_columns | 60 | 0.8333 | 1.0000 | 1.0000 | 0.5000 |
| dev | mixed_figure_table | 60 | 0.9897 | 0.9690 | 1.0000 | 1.0000 |
| dev | multi_table | 60 | 0.9865 | 0.9596 | 1.0000 | 1.0000 |
| dev | multiline_cells | 60 | 0.9968 | 0.9905 | 1.0000 | 1.0000 |
| dev | negative_heading | 60 | 0.9992 | 0.9977 | 1.0000 | 1.0000 |
| dev | negative_table | 60 | 1.0000 | 1.0000 | 1.0000 | 1.0000 |
| dev | numeric_negative | 90 | 0.9983 | 0.9950 | 1.0000 | 1.0000 |
| dev | ruled_table | 60 | 0.9938 | 0.9813 | 1.0000 | 1.0000 |
| dev | sidebar_notes | 60 | 0.8889 | 1.0000 | 1.0000 | 0.6667 |
| dev | span_cells | 60 | 1.0000 | 1.0000 | 1.0000 | 1.0000 |
| validation | borderless_multiline | 20 | 0.8399 | 0.8574 | 0.6623 | 1.0000 |
| validation | borderless_table | 20 | 0.9938 | 0.9814 | 1.0000 | 1.0000 |
| validation | columns | 20 | 1.0000 | 1.0000 | 1.0000 | 1.0000 |
| validation | complex_spans | 20 | 0.9809 | 0.9428 | 1.0000 | 1.0000 |
| validation | cross_page_table | 20 | 0.9805 | 0.9415 | 1.0000 | 1.0000 |
| validation | empty_cells | 20 | 0.9926 | 0.9778 | 1.0000 | 1.0000 |
| validation | hard_headings | 20 | 0.9997 | 0.9990 | 1.0000 | 1.0000 |
| validation | hard_negative_heading | 20 | 1.0000 | 1.0000 | 1.0000 | 1.0000 |
| validation | headings | 30 | 1.0000 | 1.0000 | 1.0000 | 1.0000 |
| validation | irregular_borderless_table | 30 | 0.9903 | 0.9709 | 1.0000 | 1.0000 |
| validation | japanese | 20 | 0.9833 | 0.9498 | 1.0000 | 1.0000 |
| validation | japanese_business | 40 | 0.9883 | 0.9649 | 1.0000 | 1.0000 |
| validation | japanese_vertical | 20 | 0.0911 | 0.2734 | 0.0000 | 0.0000 |
| validation | mixed_columns | 20 | 0.8000 | 1.0000 | 1.0000 | 0.4000 |
| validation | mixed_figure_table | 20 | 0.9897 | 0.9691 | 1.0000 | 1.0000 |
| validation | multi_table | 20 | 0.9866 | 0.9597 | 1.0000 | 1.0000 |
| validation | multiline_cells | 20 | 0.9968 | 0.9905 | 1.0000 | 1.0000 |
| validation | negative_heading | 20 | 0.9992 | 0.9977 | 1.0000 | 1.0000 |
| validation | negative_table | 20 | 1.0000 | 1.0000 | 1.0000 | 1.0000 |
| validation | numeric_negative | 30 | 0.9983 | 0.9950 | 1.0000 | 1.0000 |
| validation | ruled_table | 20 | 0.9938 | 0.9813 | 1.0000 | 1.0000 |
| validation | sidebar_notes | 20 | 0.8889 | 1.0000 | 1.0000 | 0.6667 |
| validation | span_cells | 20 | 1.0000 | 1.0000 | 1.0000 | 1.0000 |
| holdout | borderless_multiline | 20 | 0.8576 | 0.9092 | 0.6638 | 1.0000 |
| holdout | borderless_table | 20 | 0.9528 | 0.9585 | 0.9000 | 1.0000 |
| holdout | columns | 20 | 1.0000 | 1.0000 | 1.0000 | 1.0000 |
| holdout | complex_spans | 20 | 0.9809 | 0.9428 | 1.0000 | 1.0000 |
| holdout | cross_page_table | 20 | 0.9805 | 0.9415 | 1.0000 | 1.0000 |
| holdout | empty_cells | 20 | 0.9922 | 0.9767 | 1.0000 | 1.0000 |
| holdout | hard_headings | 20 | 0.9997 | 0.9990 | 1.0000 | 1.0000 |
| holdout | hard_negative_heading | 20 | 1.0000 | 1.0000 | 1.0000 | 1.0000 |
| holdout | headings | 30 | 1.0000 | 1.0000 | 1.0000 | 1.0000 |
| holdout | irregular_borderless_table | 30 | 0.9903 | 0.9708 | 1.0000 | 1.0000 |
| holdout | japanese | 20 | 0.9833 | 0.9500 | 1.0000 | 1.0000 |
| holdout | japanese_business | 40 | 0.9883 | 0.9649 | 1.0000 | 1.0000 |
| holdout | japanese_vertical | 20 | 0.0911 | 0.2734 | 0.0000 | 0.0000 |
| holdout | mixed_columns | 20 | 0.8000 | 1.0000 | 1.0000 | 0.4000 |
| holdout | mixed_figure_table | 20 | 0.9897 | 0.9691 | 1.0000 | 1.0000 |
| holdout | multi_table | 20 | 0.9866 | 0.9597 | 1.0000 | 1.0000 |
| holdout | multiline_cells | 20 | 0.9967 | 0.9900 | 1.0000 | 1.0000 |
| holdout | negative_heading | 20 | 0.9992 | 0.9977 | 1.0000 | 1.0000 |
| holdout | negative_table | 20 | 1.0000 | 1.0000 | 1.0000 | 1.0000 |
| holdout | numeric_negative | 30 | 0.9983 | 0.9950 | 1.0000 | 1.0000 |
| holdout | ruled_table | 20 | 0.9935 | 0.9804 | 1.0000 | 1.0000 |
| holdout | sidebar_notes | 20 | 0.8889 | 1.0000 | 1.0000 | 0.6667 |
| holdout | span_cells | 20 | 1.0000 | 1.0000 | 1.0000 | 1.0000 |
